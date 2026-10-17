//! `cargo linda config` — the terminal counterpart of `/actuator/env`.
//!
//! Inspecting the effective configuration is usually a terminal question: which
//! value wins, and where did it come from. This module answers it with the same
//! layering the application uses at startup — `application.toml`, the profile
//! files, and `LINDA_*` variables — reusing [`Environment`] instead of parsing
//! TOML again, so the CLI and the running service can never disagree.
//!
//! ```text
//! cargo linda config show                  # sources, highest precedence first
//! cargo linda config show --json           # the /actuator/env payload
//! cargo linda config get server.address    # winner, origin, and overrides
//! cargo linda config get database.password # credentials stay masked
//! cargo linda config set server.port 9090  # edit a project file in place
//! cargo linda config unset feature.debug   # drop an override
//! cargo linda config diff ../other         # what differs from another project
//! cargo linda config diff --against-profile prod
//! cargo linda config export                # the effective values as a `.env`
//! cargo linda config export --format toml --output frozen.toml
//! ```
//!
//! `export` writes the flattened effective configuration: `--format env` produces
//! exactly the `.env` the application reads (the reader and the writer live in
//! `linda_core::dotenv`, so one is the inverse of the other), and `--format toml`
//! produces a flat TOML document with dotted keys. Credentials stay masked unless
//! `--include-secrets` is passed, and anything that cannot be expressed is
//! reported instead of silently dropped.
//!
//! `set` and `unset` edit the file that should own the value — `application.toml`,
//! or `application-<profile>.toml` with `--profile` — keeping every other line,
//! comment and blank line untouched, and then load the result with the same
//! loader the application uses, so a write that does not survive a reload is
//! reported instead of silently accepted. `diff` compares two environments and
//! prints what changed between them, in `diff` order (`-` mine, `+` theirs).
//!
//! `--directory <dir>` reads another project and `--profile <name>` adds a
//! profile file; without either, the command behaves like a generated project:
//! `dev` is loaded unless `LINDA_PROFILE` already selects profiles.

use crate::error::input_error;
use linda_core::{is_sensitive, json_string_literal, masked_value, Environment};
use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// What `cargo linda config` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ConfigCommand {
    /// Lists every source with the values it provides.
    Show { json: bool },
    /// Prints the winning value of one key and the values it overrode.
    Get { key: String },
    /// Writes one property into a project file; `value` is `None` to remove it.
    Set {
        key: String,
        value: Option<String>,
        /// Writes the value verbatim instead of inferring its TOML type.
        raw: bool,
        /// Shows the resulting file without touching it.
        dry_run: bool,
    },
    /// Compares two environments: the left is `--directory`, the right is the
    /// positional directory, or the same one under another profile.
    Diff {
        against: Option<PathBuf>,
        against_profiles: Vec<String>,
        json: bool,
    },
    /// Writes the effective configuration out, as a `.env` or a flat TOML file.
    Export {
        format: ExportFormat,
        /// Writes credential-shaped values instead of masking them.
        include_secrets: bool,
        /// Destination file; stdout when absent.
        output: Option<PathBuf>,
        /// Allows overwriting an existing destination.
        force: bool,
    },
}

/// The shape [`ConfigCommand::Export`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportFormat {
    /// `LINDA_*` lines, the file `Environment::from_directory` and
    /// `cargo linda run` read.
    Env,
    /// A flat TOML document: dotted keys, every value a string.
    Toml,
}

impl ExportFormat {
    /// Parses the `--format` value.
    fn parse(value: &str) -> Result<Self, Box<dyn Error>> {
        match value {
            "env" => Ok(Self::Env),
            "toml" => Ok(Self::Toml),
            other => Err(input_error(format!(
                "unknown `--format` value `{other}`; use `env` or `toml`"
            ))),
        }
    }
}

/// Parsed arguments of `cargo linda config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ConfigOptions {
    pub(super) command: ConfigCommand,
    /// Directory holding `application.toml` and its profile variants.
    pub(super) directory: PathBuf,
    /// Profiles loaded on top of the base file, in increasing precedence.
    pub(super) profiles: Vec<String>,
}

const USAGE: &str = "Usage: cargo linda config <show|get|set|unset|diff|export> [options]\n\
\n\
  cargo linda config show [--json] [--directory <dir>] [--profile <name>]\n\
  cargo linda config get <key> [--directory <dir>] [--profile <name>]\n\
  cargo linda config set <key> <value> [--profile <name>] [--raw] [--dry-run]\n\
  cargo linda config unset <key> [--profile <name>] [--dry-run]\n\
  cargo linda config diff [<directory>] [--against-profile <name>] [--json]\n\
  cargo linda config export [--format env|toml] [--output <file>] [--force]\n\
\n\
Options:\n\
  --directory <dir>  Project directory to read (default: the current one)\n\
  --profile <name>   Load `application-<name>.toml` as well; repeatable\n\
  --json             Print the /actuator/env payload instead of a table\n\
  --raw              Write the value exactly as given (arrays, quotes, units)\n\
  --dry-run          Print the file `set` or `unset` would write\n\
  --against-profile  Profiles of the right-hand side of `diff`; repeatable\n\
  --format <name>    Shape `export` writes: `env` (default) or `toml`\n\
  --output <file>    Write `export` there instead of stdout\n\
  --force            Overwrite an existing `--output` file\n\
  --include-secrets  Write credentials instead of masking them\n\
\n\
With `--profile`, `set` and `unset` edit `application-<name>.toml`; without it,\n\
they edit `application.toml` and only one profile may be given.\n";

/// Reads the `config` arguments.
///
/// `export` exists in the help text above; it is listed here as well so a reader
/// of the parser sees every subcommand in one place: `show`, `get`, `set`,
/// `unset`, `diff`, `export`, and `help`.
pub(super) fn parse_arguments(arguments: &[String]) -> Result<ConfigOptions, Box<dyn Error>> {
    let mut arguments = arguments.iter();
    let subcommand = arguments
        .next()
        .ok_or_else(|| input_error(format!("`config` needs a subcommand\n\n{USAGE}")))?;
    // The subcommand fixes the shape of the command, so later flags can be
    // validated against it (a `--json` on `get` is a mistake, not a no-op).
    let mut command = match subcommand.as_str() {
        "show" => ConfigCommand::Show { json: false },
        "get" => {
            let key = arguments.next().ok_or_else(|| {
                input_error(format!("`config get` needs a property name\n\n{USAGE}"))
            })?;
            ConfigCommand::Get { key: key.clone() }
        }
        "set" => {
            let key = arguments.next().ok_or_else(|| {
                input_error(format!("`config set` needs a property name\n\n{USAGE}"))
            })?;
            let value = arguments.next().ok_or_else(|| {
                input_error(format!("`config set` needs a value for `{key}`\n\n{USAGE}"))
            })?;
            // A flag in value position is a mistake, not a value called
            // `--json`; anything else is taken literally, so quoting works.
            if SET_FLAGS.contains(&value.as_str()) {
                return Err(input_error(format!(
                    "`config set` needs a value for `{key}`, found the flag `{value}`\n\n{USAGE}"
                )));
            }
            ConfigCommand::Set {
                key: key.clone(),
                value: Some(value.clone()),
                raw: false,
                dry_run: false,
            }
        }
        "unset" => {
            let key = arguments.next().ok_or_else(|| {
                input_error(format!("`config unset` needs a property name\n\n{USAGE}"))
            })?;
            ConfigCommand::Set {
                key: key.clone(),
                value: None,
                raw: false,
                dry_run: false,
            }
        }
        "diff" => ConfigCommand::Diff {
            against: None,
            against_profiles: Vec::new(),
            json: false,
        },
        "export" => ConfigCommand::Export {
            format: ExportFormat::Env,
            include_secrets: false,
            output: None,
            force: false,
        },
        "help" | "--help" | "-h" => return Err(input_error(USAGE.trim_end().to_string())),
        other => {
            return Err(input_error(format!(
                "unknown `config` subcommand `{other}`\n\n{USAGE}"
            )))
        }
    };
    let mut options = ConfigOptions {
        command: ConfigCommand::Show { json: false },
        directory: PathBuf::from("."),
        profiles: Vec::new(),
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--json" => match &mut command {
                ConfigCommand::Show { json } | ConfigCommand::Diff { json, .. } => *json = true,
                _ => {
                    return Err(input_error(
                        "`--json` only applies to `config show` and `config diff`",
                    ))
                }
            },
            "--raw" => match &mut command {
                ConfigCommand::Set {
                    value: Some(_),
                    raw,
                    ..
                } => *raw = true,
                ConfigCommand::Set { .. } => {
                    return Err(input_error(
                        "`--raw` needs a value, so it only applies to `config set`",
                    ))
                }
                _ => return Err(input_error("`--raw` only applies to `config set`")),
            },
            "--dry-run" => match &mut command {
                ConfigCommand::Set { dry_run, .. } => *dry_run = true,
                _ => {
                    return Err(input_error(
                        "`--dry-run` only applies to `config set` and `config unset`",
                    ))
                }
            },
            "--against-profile" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| input_error("`--against-profile` needs a name"))?;
                match &mut command {
                    ConfigCommand::Diff {
                        against_profiles, ..
                    } => against_profiles.push(value.clone()),
                    _ => {
                        return Err(input_error(
                            "`--against-profile` only applies to `config diff`",
                        ))
                    }
                }
            }
            option if option.starts_with("--against-profile=") => {
                let value = &option["--against-profile=".len()..];
                match &mut command {
                    ConfigCommand::Diff {
                        against_profiles, ..
                    } => against_profiles.push(value.to_owned()),
                    _ => {
                        return Err(input_error(
                            "`--against-profile` only applies to `config diff`",
                        ))
                    }
                }
            }
            "--format" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| input_error("`--format` needs `env` or `toml`"))?;
                match &mut command {
                    ConfigCommand::Export { format, .. } => *format = ExportFormat::parse(value)?,
                    _ => return Err(input_error("`--format` only applies to `config export`")),
                }
            }
            option if option.starts_with("--format=") => {
                let value = &option["--format=".len()..];
                match &mut command {
                    ConfigCommand::Export { format, .. } => *format = ExportFormat::parse(value)?,
                    _ => return Err(input_error("`--format` only applies to `config export`")),
                }
            }
            "--output" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| input_error("`--output` needs a path"))?;
                match &mut command {
                    ConfigCommand::Export { output, .. } => *output = Some(PathBuf::from(value)),
                    _ => return Err(input_error("`--output` only applies to `config export`")),
                }
            }
            option if option.starts_with("--output=") => {
                let value = &option["--output=".len()..];
                match &mut command {
                    ConfigCommand::Export { output, .. } => *output = Some(PathBuf::from(value)),
                    _ => return Err(input_error("`--output` only applies to `config export`")),
                }
            }
            "--force" => match &mut command {
                ConfigCommand::Export { force, .. } => *force = true,
                _ => return Err(input_error("`--force` only applies to `config export`")),
            },
            "--include-secrets" => match &mut command {
                ConfigCommand::Export {
                    include_secrets, ..
                } => *include_secrets = true,
                _ => {
                    return Err(input_error(
                        "`--include-secrets` only applies to `config export`",
                    ))
                }
            },
            "--directory" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| input_error("`--directory` needs a path"))?;
                options.directory = PathBuf::from(value);
            }
            "--profile" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| input_error("`--profile` needs a name"))?;
                options.profiles.push(value.clone());
            }
            option if option.starts_with("--directory=") => {
                options.directory = PathBuf::from(&option["--directory=".len()..]);
            }
            option if option.starts_with("--profile=") => {
                options
                    .profiles
                    .push(option["--profile=".len()..].to_owned());
            }
            other if !other.starts_with('-') => match &mut command {
                ConfigCommand::Diff { against, .. } => {
                    if against.is_some() {
                        return Err(input_error(format!(
                            "`config diff` compares two environments, but `{}` is a third one\n\n{USAGE}",
                            other
                        )));
                    }
                    *against = Some(PathBuf::from(other));
                }
                _ => {
                    return Err(input_error(format!(
                        "unknown argument `{other}`\n\n{USAGE}"
                    )))
                }
            },
            other => {
                return Err(input_error(format!(
                    "unknown argument `{other}`\n\n{USAGE}"
                )))
            }
        }
    }
    options.command = command;
    Ok(options)
}

/// Flags `config set` refuses to take as the value: they are far more likely to
/// be a misplaced option than a literal.
const SET_FLAGS: &[&str] = &[
    "--json",
    "--raw",
    "--dry-run",
    "--directory",
    "--profile",
    "--against-profile",
    "--format",
    "--output",
    "--force",
    "--include-secrets",
];

/// Runs `cargo linda config`, printing the report to stdout.
pub(super) fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let options = parse_arguments(arguments)?;
    let environment = load_environment(&options)?;
    match &options.command {
        ConfigCommand::Show { json: false } => print!("{}", render_sources(&environment)),
        ConfigCommand::Show { json: true } => print!("{}", render_json(&environment)),
        ConfigCommand::Get { key } => print!("{}", render_value(&environment, key)?),
        ConfigCommand::Set {
            key,
            value,
            raw,
            dry_run,
        } => write_property(&options, key, value.as_deref(), *raw, *dry_run)?,
        ConfigCommand::Export {
            format,
            include_secrets,
            output,
            force,
        } => {
            let rendered = render_export(&environment, &options, *format, *include_secrets);
            // Warnings go to stderr so a redirected export file stays valid on its
            // own: only comments and assignments reach stdout.
            for warning in &rendered.warnings {
                eprintln!("warning: {warning}");
            }
            write_export(&rendered.content, output.as_deref(), *force)?;
        }
        ConfigCommand::Diff {
            against,
            against_profiles,
            json,
        } => {
            // Two identical sides are never what the user meant: a diff needs a
            // second directory or another profile list.
            if against.is_none() && against_profiles.is_empty() {
                return Err(input_error(format!(
                    "`config diff` needs a second environment: pass a directory or `--against-profile`\n\n{USAGE}"
                )));
            }
            let right = load_comparison(&options, against.as_deref(), against_profiles)?;
            let right_directory = against.clone().unwrap_or_else(|| options.directory.clone());
            print!(
                "{}",
                render_diff(
                    &environment,
                    &options.directory,
                    &right,
                    &right_directory,
                    *json
                )
            );
        }
    }
    Ok(())
}

/// Loads the environment the way a generated project does at startup.
pub(super) fn load_environment(options: &ConfigOptions) -> Result<Environment, Box<dyn Error>> {
    let profiles = selected_profiles(
        &options.profiles,
        std::env::var_os("LINDA_PROFILE").is_some(),
    );
    Ok(Environment::from_directory(&options.directory, profiles)?)
}

/// Profiles the loader receives, mirroring what a generated project selects.
///
/// `LINDA_PROFILE` is honoured by [`Environment::from_directory`] itself, so the
/// `dev` default is only added when neither the flag nor the variable chooses a
/// profile — otherwise the variable would be overridden by an implicit `dev`.
pub(super) fn selected_profiles(flags: &[String], linda_profile_is_set: bool) -> Vec<String> {
    if flags.is_empty() && !linda_profile_is_set {
        return vec!["dev".to_owned()];
    }
    flags.to_vec()
}

/// Renders every source with the values it provides, highest precedence first.
pub(super) fn render_sources(environment: &Environment) -> String {
    let sources = environment.property_sources();
    let mut output = format!(
        "Configuration sources in order of precedence (highest first){}:\n",
        describe_profiles(environment.active_profiles())
    );
    if sources.is_empty() {
        output.push_str("  no configuration values found\n");
        return output;
    }
    for source in sources.sources() {
        output.push_str(&format!("\n{}\n", source.name));
        for (key, value) in &source.properties {
            output.push_str(&format!("  {key} = {}\n", masked_value(key, &value.value)));
        }
    }
    output
}

/// Renders the payload `/actuator/env` serves, for scripts and diffing.
pub(super) fn render_json(environment: &Environment) -> String {
    let mut json = environment
        .property_sources()
        .to_json(environment.active_profiles());
    json.push('\n');
    json
}

/// An export and what it could not express.
pub(super) struct RenderedExport {
    /// The document, header comments included.
    pub(super) content: String,
    /// What the caller should be told, one line per problem.
    pub(super) warnings: Vec<String>,
}

/// Renders the effective configuration as a `.env` or a flat TOML document.
///
/// The header names the project and the profiles, because an exported file is
/// read later, out of context, and whoever opens it has to know what it is a
/// snapshot of. The rest is one line per property in key order: `LINDA_*`
/// assignments for `env`, dotted `key = "value"` pairs for `toml`.
pub(super) fn render_export(
    environment: &Environment,
    options: &ConfigOptions,
    format: ExportFormat,
    include_secrets: bool,
) -> RenderedExport {
    let subject = format!(
        "{}{}",
        options.directory.display(),
        describe_profiles(environment.active_profiles())
    );
    let mut warnings = Vec::new();
    let mut content = String::new();
    match format {
        ExportFormat::Env => {
            let export = environment.to_dotenv(include_secrets);
            content.push_str(&format!(
                "# Effective configuration of {subject}, as a `.env`.\n\
                 # `Environment::from_directory` and `cargo linda run` read it: every\n\
                 # `LINDA_*` name sets the property it spells out.\n\
                 # Profiles are already applied, so the values below are the winners.\n"
            ));
            if !export.masked.is_empty() {
                warnings.push(format!(
                    "{} credential-shaped {} written masked ({}); pass --include-secrets to export the real value",
                    export.masked.len(),
                    if export.masked.len() == 1 { "property was" } else { "properties were" },
                    export.masked.join(", ")
                ));
            }
            if !export.skipped.is_empty() {
                warnings.push(format!(
                    "{} {} no `LINDA_*` name and {} skipped: {}",
                    export.skipped.len(),
                    if export.skipped.len() == 1 {
                        "property has"
                    } else {
                        "properties have"
                    },
                    if export.skipped.len() == 1 {
                        "was"
                    } else {
                        "were"
                    },
                    export.skipped.join(", ")
                ));
                for key in &export.skipped {
                    // Inside the file too, so the gap travels with the snapshot.
                    content.push_str(&format!("# skipped: {key} (no `LINDA_*` name)\n"));
                }
            }
            content.push_str(&export.content);
        }
        ExportFormat::Toml => {
            content.push_str(&format!(
                "# Effective configuration of {subject}, as flat TOML.\n\
                 # Every key is a dotted path and every value a string, so reading it\n\
                 # back gives the same properties.\n"
            ));
            if include_secrets {
                content.push_str(
                    "# Credentials are written in the clear: keep this file out of Git.\n",
                );
            }
            let mut masked = Vec::new();
            let keys = environment
                .properties()
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let quoted = keys_sharing_a_prefix(&keys);
            for (key, value) in environment.properties() {
                let sensitive = is_sensitive(key);
                let value = if sensitive && !include_secrets {
                    masked.push(key.clone());
                    "****"
                } else {
                    value.as_str()
                };
                content.push_str(&toml_key(key, quoted.contains(key.as_str())));
                content.push_str(" = ");
                content.push_str(&quote_toml_string(value));
                content.push('\n');
            }
            if !masked.is_empty() {
                warnings.push(format!(
                    "{} credential-shaped {} written masked ({}); pass --include-secrets to export the real value",
                    masked.len(),
                    if masked.len() == 1 { "property was" } else { "properties were" },
                    masked.join(", ")
                ));
            }
        }
    }
    RenderedExport { content, warnings }
}

/// Writes an export to `output`, or prints it when there is none.
///
/// An existing destination is an error unless `--force` says otherwise: `.env`
/// is exactly the kind of file that holds something nobody can regenerate.
pub(super) fn write_export(
    content: &str,
    output: Option<&Path>,
    force: bool,
) -> Result<(), Box<dyn Error>> {
    let Some(path) = output else {
        print!("{content}");
        return Ok(());
    };
    if path.exists() && !force {
        return Err(input_error(format!(
            "`{}` already exists; pass --force to overwrite it",
            path.display()
        )));
    }
    fs::write(path, content)?;
    println!(
        "wrote {} line(s) to {}",
        content.lines().count(),
        path.display()
    );
    Ok(())
}

/// Keys that share a name prefix with another key.
///
/// A flat configuration can hold both `logging.level` and `logging.level.root` —
/// one file sets `[logging] level`, and a `.env` sets something deeper. As dotted
/// keys that is invalid TOML: `logging.level` would be a string and a table at the
/// same time, which a parser rejects. Written fully quoted, each is one key whose
/// name happens to contain dots, which is exactly the flat key the loader reads
/// back, so the document stays valid and lossless.
fn keys_sharing_a_prefix(keys: &[&str]) -> BTreeSet<String> {
    let mut quoted = BTreeSet::new();
    for key in keys {
        for other in keys {
            if key == other {
                continue;
            }
            let (shorter, longer) = if key.len() < other.len() {
                (key, other)
            } else {
                (other, key)
            };
            if longer.starts_with(shorter) && longer.as_bytes().get(shorter.len()) == Some(&b'.') {
                quoted.insert(shorter.to_string());
                quoted.insert(longer.to_string());
            }
        }
    }
    quoted
}

/// `key` as a TOML key: dotted segments, or one quoted key when it conflicts.
fn toml_key(key: &str, quoted: bool) -> String {
    if quoted {
        return quote_toml_string(key);
    }
    key.split('.')
        .map(|segment| {
            let bare = !segment.is_empty()
                && segment.chars().all(|character| {
                    character.is_ascii_alphanumeric() || character == '_' || character == '-'
                });
            if bare {
                segment.to_owned()
            } else {
                quote_toml_string(segment)
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Renders the winning value of `key` with its origin and overridden values.
pub(super) fn render_value(environment: &Environment, key: &str) -> Result<String, Box<dyn Error>> {
    let value = environment.get(key).ok_or_else(|| {
        input_error(format!(
            "no configuration property named `{key}`; try `cargo linda config show`"
        ))
    })?;
    let origin = environment.origin(key).unwrap_or("unknown");
    let mut output = format!("{key} = {} ({origin})\n", masked_value(key, value));
    let history = environment.value_history(key);
    // The winning entry is the last one applied; anything before it was overridden.
    if history.len() > 1 {
        output.push_str("  overridden:\n");
        for (source, previous) in &history[..history.len() - 1] {
            output.push_str(&format!("    {} ({source})\n", masked_value(key, previous)));
        }
    }
    Ok(output)
}

/// File `set` and `unset` edit for the selected profiles.
///
/// A profile file is the natural home of a value that only applies there, so
/// `--profile` picks the file instead of filtering afterwards; more than one
/// profile would mean writing several files at once, which is refused.
pub(super) fn target_file(profiles: &[String]) -> Result<String, Box<dyn Error>> {
    match profiles {
        [] => Ok("application.toml".to_owned()),
        [profile] => {
            if profile.is_empty() {
                return Err(input_error("`--profile` needs a name"));
            }
            Ok(format!("application-{profile}.toml"))
        }
        _ => Err(input_error(
            "`config set` writes one file, so give at most one `--profile`",
        )),
    }
}

/// Writes, or removes, one property and then checks the result with the loader.
fn write_property(
    options: &ConfigOptions,
    key: &str,
    value: Option<&str>,
    raw: bool,
    dry_run: bool,
) -> Result<(), Box<dyn Error>> {
    let file = target_file(&options.profiles)?;
    let formatted = match value {
        Some(value) => Some(format_toml_value(value, raw).map_err(input_error)?),
        None => None,
    };
    let path = options.directory.join(&file);
    let document = match fs::read_to_string(&path) {
        Ok(document) => document,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(Box::new(error)),
    };
    let updated = apply_set(&document, key, formatted.as_deref())
        .map_err(|message| input_error(format!("{message} in {file}")))?;
    if dry_run {
        print!("Would write {file}:\n{updated}");
        return Ok(());
    }
    fs::write(&path, &updated)?;
    match value {
        Some(_) => println!("updated {file}"),
        None => println!("updated {file} (removed {key})"),
    }
    // Reloading the way the application does is the only honest confirmation:
    // a write that another source overrides, or that no selected profile loads,
    // is reported instead of being assumed to have taken effect.
    let environment = load_environment(options)?;
    match environment.get(key) {
        Some(winner) => {
            let origin = environment.origin(key).unwrap_or("unknown");
            println!("{} = {} ({origin})", key, masked_value(key, winner));
            if origin != file {
                println!(
                    "note: another source wins over {file}; `cargo linda config get {key}` shows the order"
                );
            }
        }
        None if value.is_some() => println!(
            "note: {file} was written but `{key}` does not resolve with the selected profiles"
        ),
        None => println!("{key} is no longer set"),
    }
    Ok(())
}

/// Renders `value` the way TOML would read it back as the value the user meant.
///
/// Numbers and booleans are written bare so `server.port = 9090` stays an
/// integer; anything else is quoted, which is what keeps a URL, a version, or a
/// timestamp from turning into a syntax error. `--raw` skips the inference for
/// values that are TOML already, arrays above all.
pub(super) fn format_toml_value(raw: &str, verbatim: bool) -> Result<String, String> {
    if raw.contains('\n') || raw.contains('\r') {
        return Err("a value cannot span lines".to_owned());
    }
    if verbatim {
        return Ok(raw.to_owned());
    }
    if raw == "true" || raw == "false" {
        return Ok(raw.to_owned());
    }
    if looks_like_integer(raw) {
        return match raw.parse::<i64>() {
            Ok(_) => Ok(raw.to_owned()),
            Err(_) => Err(format!(
                "`{raw}` is outside the TOML integer range; quote it or pass --raw"
            )),
        };
    }
    if looks_like_float(raw) {
        return Ok(raw.to_owned());
    }
    Ok(quote_toml_string(raw))
}

/// Whether `text` is shaped like a TOML integer: an optional sign and digits,
/// with no leading zero, the way TOML spells them.
fn looks_like_integer(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
}

/// Whether `text` is shaped like a TOML float, dot and all.
///
/// Rust's parser also accepts `inf` and `nan`; TOML spells those `inf` and
/// `nan` too, but a bare word is far more likely to be user text, so only
/// decimals count here.
fn looks_like_float(text: &str) -> bool {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mantissa_is_a_float = match mantissa.split_once('.') {
        Some((integer, fraction)) => digits(integer) && digits(fraction),
        // Without a dot, only an exponent makes it a float: `1e3`.
        None => exponent.is_some() && digits(mantissa),
    };
    if !mantissa_is_a_float {
        return false;
    }
    match exponent {
        None => true,
        Some(exponent) => digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)),
    }
}

/// Quotes `raw` as a TOML basic string, escaping what TOML reserves.
///
/// Newlines are escaped too: `config set` refuses a value that spans lines, but
/// an exported value can hold one — a `.env` value with a `\n` escape produces a
/// real line break — and a raw one inside quotes would be invalid TOML.
fn quote_toml_string(raw: &str) -> String {
    let mut quoted = String::with_capacity(raw.len() + 2);
    quoted.push('"');
    for character in raw.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// One line of a TOML document, classified so edits can be surgical.
enum DocumentLine {
    /// A `[table]` or `[[array]]` header and the name it opens.
    Header { name: String, array: bool },
    /// A `key = value` assignment and the flat key it defines.
    Entry { key: String },
    /// Blank lines, comments, and anything this editor leaves untouched.
    Other,
}

/// Classifies every line, resolving keys against the table they appear in.
fn scan_document(document: &str) -> Vec<DocumentLine> {
    let mut lines = Vec::new();
    let mut table: Option<String> = None;
    for line in document.lines() {
        let trimmed = line.trim();
        if let Some((name, array)) = table_header(trimmed) {
            lines.push(DocumentLine::Header {
                name: name.clone(),
                array,
            });
            table = Some(name);
            continue;
        }
        match local_key(trimmed) {
            Some(local) => {
                let key = match &table {
                    Some(table) => format!("{table}.{local}"),
                    None => local,
                };
                lines.push(DocumentLine::Entry { key });
            }
            None => lines.push(DocumentLine::Other),
        }
    }
    lines
}

/// Reads `[table]` and `[[array]]` headers, tolerating spacing and quotes.
fn table_header(trimmed: &str) -> Option<(String, bool)> {
    if !trimmed.starts_with('[') {
        return None;
    }
    let array = trimmed.starts_with("[[");
    let close = if array { "]]" } else { "]" };
    let rest = if array { &trimmed[2..] } else { &trimmed[1..] };
    let end = rest.find(close)?;
    let name = rest[..end].trim().trim_matches(['"', '\'']).to_owned();
    if name.is_empty() {
        return None;
    }
    Some((name, array))
}

/// Reads the key of a `key = value` line, if the line is one.
fn local_key(trimmed: &str) -> Option<String> {
    let equals = assignment(trimmed)?;
    let key = trimmed[..equals].trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    let unquoted = key
        .split('.')
        .map(|part| part.trim_matches(['"', '\'']).to_owned())
        .collect::<Vec<_>>();
    if unquoted.iter().any(|part| part.is_empty()) {
        return None;
    }
    Some(unquoted.join("."))
}

/// Byte offset of the `=` that assigns a value, ignoring quoted text.
fn assignment(line: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (index, character) in line.char_indices() {
        match quote {
            Some(opening) if character == opening => quote = None,
            Some(_) => {}
            None => match character {
                '"' | '\'' => quote = Some(character),
                '#' => return None,
                '=' => return Some(index),
                _ => {}
            },
        }
    }
    None
}

/// Byte offset of the comment that ends a value, ignoring quoted text.
fn comment_start(line: &str, from: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (index, character) in line.char_indices().skip_while(|(index, _)| *index < from) {
        match quote {
            Some(opening) if character == opening => quote = None,
            Some(_) => {}
            None => match character {
                '"' | '\'' => quote = Some(character),
                '#' => return Some(index),
                _ => {}
            },
        }
    }
    None
}

/// Splits a flat key into the table that owns it and the name inside it.
fn split_key(key: &str) -> (&str, &str) {
    match key.rsplit_once('.') {
        Some((table, leaf)) => (table, leaf),
        None => ("", key),
    }
}

/// Applies one edit to a TOML document, keeping every other line as it is.
///
/// Lines the editor does not understand — comments, blank lines, multi-line
/// strings — are copied verbatim, so a hand-written file keeps its prose. A
/// missing value is appended to the table that owns it, or to the top-level
/// region when there is no such table, which is the only place a dotted key can
/// be written once tables exist. `Err` carries a sentence naming what blocked
/// the edit; the caller adds the file name.
pub(super) fn apply_set(document: &str, key: &str, value: Option<&str>) -> Result<String, String> {
    let lines = scan_document(document);
    let existing = lines
        .iter()
        .position(|line| matches!(line, DocumentLine::Entry { key: k } if k == key));
    match value {
        Some(value) => match existing {
            Some(index) => {
                let mut updated: Vec<String> = document.lines().map(str::to_owned).collect();
                updated[index] = replace_value(&updated[index], value);
                Ok(finish(updated))
            }
            None => insert_value(document, &lines, key, value),
        },
        None => {
            let Some(index) = existing else {
                return Err(format!("`{key}` is not set, so there is nothing to remove"));
            };
            let mut updated: Vec<String> = document.lines().map(str::to_owned).collect();
            updated.remove(index);
            // A table left without a single key is noise, so it goes with it.
            if let Some(header) = enclosing_table(&lines, index) {
                let empty = updated
                    .iter()
                    .skip(header + 1)
                    .take_while(|line| !line.trim_start().starts_with('['))
                    .all(|line| local_key(line.trim()).is_none());
                if empty {
                    updated.remove(header);
                    if updated
                        .get(header)
                        .is_some_and(|line| line.trim().is_empty())
                    {
                        updated.remove(header);
                    }
                }
            }
            Ok(finish(updated))
        }
    }
}

/// Index of the `[table]` header `index` belongs to, when it is inside one.
fn enclosing_table(lines: &[DocumentLine], index: usize) -> Option<usize> {
    lines[..index]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(position, line)| match line {
            DocumentLine::Header { array: false, .. } => Some(position),
            DocumentLine::Header { array: true, .. } => None,
            _ => None,
        })
}

/// Replaces the value of an assignment, keeping its key and trailing comment.
fn replace_value(line: &str, value: &str) -> String {
    let Some(equals) = assignment(line) else {
        return format!("{line} = {value}");
    };
    let comment = comment_start(line, equals)
        .map(|start| format!(" {}", line[start..].trim_end()))
        .unwrap_or_default();
    format!("{} = {value}{comment}", line[..equals].trim_end())
}

/// Adds `key` to the document: inside its table when there is one, otherwise in
/// the top-level region, which must precede every header to stay top-level.
fn insert_value(
    document: &str,
    lines: &[DocumentLine],
    key: &str,
    value: &str,
) -> Result<String, String> {
    let (table, leaf) = split_key(key);
    for line in lines {
        match line {
            DocumentLine::Header { name, array } => {
                if name == key {
                    return Err(format!(
                        "`{key}` is {} in this file, so set a key inside it instead",
                        if *array {
                            "an array of tables"
                        } else {
                            "a table"
                        }
                    ));
                }
            }
            DocumentLine::Entry { key: existing } => {
                if existing.starts_with(&format!("{key}.")) {
                    return Err(format!(
                        "`{key}` would collide with the existing `{existing}`"
                    ));
                }
                if !table.is_empty() && existing == table {
                    return Err(format!(
                        "`{table}` is already a value, so `{key}` cannot be added"
                    ));
                }
            }
            DocumentLine::Other => {}
        }
    }
    let mut updated: Vec<String> = document.lines().map(str::to_owned).collect();
    let (position, text) = if !table.is_empty() {
        match lines
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, line)| match line {
                DocumentLine::Header { name, array: false } if name == table => Some(index),
                _ => None,
            }) {
            Some(header) => {
                let room = lines
                    .iter()
                    .enumerate()
                    .skip(header + 1)
                    .take_while(|(_, line)| !matches!(line, DocumentLine::Header { .. }))
                    .filter(|(_, line)| matches!(line, DocumentLine::Entry { .. }))
                    .map(|(index, _)| index)
                    .last()
                    .unwrap_or(header);
                (room + 1, format!("{leaf} = {value}"))
            }
            // No such table: the key is written dotted, at the top level.
            None => (top_level_end(lines), format!("{key} = {value}")),
        }
    } else {
        (top_level_end(lines), format!("{key} = {value}"))
    };
    updated.insert(position, text);
    // A blank line keeps the header below visually separate from the value
    // written above it, unless the file already has one.
    let previous_is_blank = position > 0
        && updated
            .get(position - 1)
            .is_some_and(|line| line.trim().is_empty());
    if !previous_is_blank
        && updated
            .get(position + 1)
            .is_some_and(|line| line.trim_start().starts_with('['))
    {
        updated.insert(position + 1, String::new());
    }
    Ok(finish(updated))
}

/// Line after which a top-level key can be added: the end of the region that
/// precedes the first header, so the value stays outside every table.
fn top_level_end(lines: &[DocumentLine]) -> usize {
    let first_header = lines
        .iter()
        .position(|line| matches!(line, DocumentLine::Header { .. }))
        .unwrap_or(lines.len());
    lines[..first_header]
        .iter()
        .enumerate()
        .filter(|(_, line)| !matches!(line, DocumentLine::Other))
        .map(|(index, _)| index)
        .next_back()
        .map(|index| index + 1)
        .unwrap_or(0)
}

/// Joins the lines back, ending the file with exactly one newline.
fn finish(lines: Vec<String>) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut document = lines.join("\n");
    while document.ends_with("\n\n") {
        document.pop();
    }
    if !document.ends_with('\n') {
        document.push('\n');
    }
    document
}

/// Loads the right-hand side of `diff`: another directory, another profile
/// list, or both.
fn load_comparison(
    options: &ConfigOptions,
    against: Option<&Path>,
    against_profiles: &[String],
) -> Result<Environment, Box<dyn Error>> {
    let right = ConfigOptions {
        command: ConfigCommand::Show { json: false },
        directory: against
            .map(Path::to_path_buf)
            .unwrap_or_else(|| options.directory.clone()),
        profiles: if against_profiles.is_empty() {
            options.profiles.clone()
        } else {
            against_profiles.to_vec()
        },
    };
    load_environment(&right)
}

/// One property that differs between the two environments.
enum Difference<'a> {
    /// Only the right-hand side has it.
    Added {
        key: &'a str,
        value: &'a str,
        origin: &'a str,
    },
    /// Only the left-hand side has it.
    Removed {
        key: &'a str,
        value: &'a str,
        origin: &'a str,
    },
    /// Both have it with different winning values.
    Changed {
        key: &'a str,
        left: &'a str,
        right: &'a str,
        left_origin: &'a str,
        right_origin: &'a str,
    },
}

/// Compares two environments and prints what changed, in `diff` order.
///
/// Values are masked exactly like `show` and `get`, so comparing two projects
/// never prints a credential; a key that exists on both sides with the same
/// winning value is only counted. Keys are visited in name order, so the output
/// is stable for scripts and easy to read for humans.
pub(super) fn render_diff(
    left: &Environment,
    left_directory: &Path,
    right: &Environment,
    right_directory: &Path,
    json: bool,
) -> String {
    let keys: BTreeSet<&String> = left
        .properties()
        .keys()
        .chain(right.properties().keys())
        .collect();
    let mut differences = Vec::new();
    let mut unchanged = 0;
    for key in keys {
        match (left.get(key), right.get(key)) {
            (Some(before), Some(after)) if before == after => unchanged += 1,
            (Some(before), Some(after)) => differences.push(Difference::Changed {
                key,
                left: before,
                right: after,
                left_origin: left.origin(key).unwrap_or("unknown"),
                right_origin: right.origin(key).unwrap_or("unknown"),
            }),
            (Some(before), None) => differences.push(Difference::Removed {
                key,
                value: before,
                origin: left.origin(key).unwrap_or("unknown"),
            }),
            (None, Some(after)) => differences.push(Difference::Added {
                key,
                value: after,
                origin: right.origin(key).unwrap_or("unknown"),
            }),
            (None, None) => {}
        }
    }
    let left_label = describe_environment(left_directory, left.active_profiles());
    let right_label = describe_environment(right_directory, right.active_profiles());
    if json {
        return render_diff_json(
            &left_label,
            left.active_profiles(),
            &right_label,
            right.active_profiles(),
            &differences,
            unchanged,
        );
    }
    let mut output = format!("Comparing {left_label} with {right_label}:\n");
    if left.active_profiles() != right.active_profiles() {
        output.push_str(&format!(
            "  profiles: [{}] -> [{}]\n",
            left.active_profiles().join(", "),
            right.active_profiles().join(", ")
        ));
    }
    if differences.is_empty() {
        output.push_str(&format!(
            "\nno differences across {} propert{}\n",
            unchanged,
            if unchanged == 1 { "y" } else { "ies" }
        ));
        return output;
    }
    output.push('\n');
    for difference in &differences {
        match difference {
            Difference::Added { key, value, origin } => output.push_str(&format!(
                "+ {key} = {} ({origin})\n",
                masked_value(key, value)
            )),
            Difference::Removed { key, value, origin } => output.push_str(&format!(
                "- {key} = {} ({origin})\n",
                masked_value(key, value)
            )),
            Difference::Changed {
                key,
                left,
                right,
                left_origin,
                right_origin,
            } => output.push_str(&format!(
                "~ {key}: {} ({left_origin}) -> {} ({right_origin})\n",
                masked_value(key, left),
                masked_value(key, right)
            )),
        }
    }
    output.push('\n');
    let mut summary = Vec::new();
    for (label, count) in [
        (
            "added",
            count_of(&differences, |difference| {
                matches!(difference, Difference::Added { .. })
            }),
        ),
        (
            "removed",
            count_of(&differences, |difference| {
                matches!(difference, Difference::Removed { .. })
            }),
        ),
        (
            "changed",
            count_of(&differences, |difference| {
                matches!(difference, Difference::Changed { .. })
            }),
        ),
    ] {
        if count > 0 {
            summary.push(format!("{count} {label}"));
        }
    }
    summary.push(format!("{unchanged} unchanged"));
    output.push_str(&summary.join(", "));
    output.push('\n');
    output
}

fn count_of(differences: &[Difference<'_>], matches: impl Fn(&Difference<'_>) -> bool) -> usize {
    differences
        .iter()
        .filter(|difference| matches(difference))
        .count()
}

/// The `diff --json` payload: the same sentences, ready for a script.
fn render_diff_json(
    left_label: &str,
    left_profiles: &[String],
    right_label: &str,
    right_profiles: &[String],
    differences: &[Difference<'_>],
    unchanged: usize,
) -> String {
    let profiles = |profiles: &[String]| {
        profiles
            .iter()
            .map(|profile| json_string_literal(profile))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    for difference in differences {
        match difference {
            Difference::Added { key, value, origin } => added.push(format!(
                "{{\"key\":{},\"value\":{},\"origin\":{}}}",
                json_string_literal(key),
                json_string_literal(&masked_value(key, value)),
                json_string_literal(origin)
            )),
            Difference::Removed { key, value, origin } => removed.push(format!(
                "{{\"key\":{},\"value\":{},\"origin\":{}}}",
                json_string_literal(key),
                json_string_literal(&masked_value(key, value)),
                json_string_literal(origin)
            )),
            Difference::Changed {
                key,
                left,
                right,
                left_origin,
                right_origin,
            } => changed.push(format!(
                "{{\"key\":{},\"left\":{},\"right\":{},\"leftOrigin\":{},\"rightOrigin\":{}}}",
                json_string_literal(key),
                json_string_literal(&masked_value(key, left)),
                json_string_literal(&masked_value(key, right)),
                json_string_literal(left_origin),
                json_string_literal(right_origin)
            )),
        }
    }
    format!(
        "{{\"left\":{{\"label\":{},\"profiles\":[{}]}},\"right\":{{\"label\":{},\"profiles\":[{}]}},\"added\":[{}],\"removed\":[{}],\"changed\":[{}],\"unchanged\":{unchanged}}}\n",
        json_string_literal(left_label),
        profiles(left_profiles),
        json_string_literal(right_label),
        profiles(right_profiles),
        added.join(","),
        removed.join(","),
        changed.join(",")
    )
}

/// Names one side of a comparison the way the header prints it.
fn describe_environment(directory: &Path, profiles: &[String]) -> String {
    let profiles = if profiles.is_empty() {
        "no profiles".to_owned()
    } else {
        profiles.join(", ")
    };
    format!("{} [{profiles}]", directory.display())
}

fn describe_profiles(profiles: &[String]) -> String {
    if profiles.is_empty() {
        String::new()
    } else {
        format!(" for the active profiles [{}]", profiles.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linda_core::EnvironmentBuilder;

    fn environment() -> Environment {
        EnvironmentBuilder::new()
            .load_str(
                "application.toml",
                "server.port = 8000\ndatabase.password = \"s3cret\"\n",
            )
            .expect("base file")
            .load_str("application-dev.toml", "server.port = 8080\n")
            .expect("profile file")
            .property("feature.debug", "true")
            .profile("dev")
            .build()
    }

    static FILE_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn arguments(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn parses_show_with_flags_and_defaults() {
        let options = parse_arguments(&arguments(&["show"])).expect("show");
        assert_eq!(options.command, ConfigCommand::Show { json: false });
        assert_eq!(options.directory, PathBuf::from("."));
        assert!(options.profiles.is_empty());

        let options = parse_arguments(&arguments(&[
            "show",
            "--json",
            "--directory",
            "services/api",
            "--profile",
            "dev",
            "--profile=local",
        ]))
        .expect("show with flags");
        assert_eq!(options.command, ConfigCommand::Show { json: true });
        assert_eq!(options.directory, PathBuf::from("services/api"));
        assert_eq!(options.profiles, vec!["dev".to_owned(), "local".to_owned()]);
    }

    #[test]
    fn parses_get_with_an_equals_directory() {
        let options =
            parse_arguments(&arguments(&["get", "server.port", "--directory=api"])).expect("get");
        assert_eq!(
            options.command,
            ConfigCommand::Get {
                key: "server.port".to_owned()
            }
        );
        assert_eq!(options.directory, PathBuf::from("api"));
    }

    #[test]
    fn rejects_incomplete_or_unknown_arguments() {
        assert!(parse_arguments(&arguments(&[])).is_err());
        assert!(parse_arguments(&arguments(&["get"])).is_err());
        assert!(parse_arguments(&arguments(&["get", "server.port", "--json"])).is_err());
        assert!(parse_arguments(&arguments(&["show", "--unknown"])).is_err());
        assert!(parse_arguments(&arguments(&["show", "--directory"])).is_err());
        assert!(parse_arguments(&arguments(&["edit"])).is_err());
    }

    #[test]
    fn show_lists_sources_highest_precedence_first_and_masks_credentials() {
        let rendered = render_sources(&environment());

        // The programmatic layer wins over both files, so it comes first.
        let programmatic = rendered.find("linda.programmatic").expect("programmatic");
        let profile = rendered.find("application-dev.toml").expect("profile file");
        let base = rendered.find("application.toml").expect("base file");
        assert!(programmatic < profile, "{rendered}");
        assert!(profile < base, "{rendered}");
        assert!(rendered.starts_with("Configuration sources in order of precedence"));
        assert!(rendered.contains("for the active profiles [dev]"));
        assert!(rendered.contains("server.port = 8080"));
        assert!(
            rendered.contains("server.port = 8000"),
            "overridden value stays visible"
        );
        assert!(rendered.contains("database.password = ****"));
        assert!(!rendered.contains("s3cret"));
    }

    #[test]
    fn show_reports_an_empty_environment() {
        let rendered = render_sources(&Environment::new());
        assert!(rendered.contains("no configuration values found"));
    }

    #[test]
    fn json_output_is_the_actuator_payload() {
        let rendered = render_json(&environment());
        assert!(rendered.starts_with("{\"activeProfiles\":[\"dev\"],\"propertySources\":["));
        assert!(rendered.contains("\"name\":\"application-dev.toml\""));
        assert!(rendered.contains("\"origin\":\"application.toml\""));
        assert!(rendered.ends_with("}\n"));
        assert!(!rendered.contains("s3cret"));
    }

    #[test]
    fn get_reports_the_winner_with_its_origin_and_overrides() {
        let rendered = render_value(&environment(), "server.port").expect("value");
        assert_eq!(
            rendered,
            "server.port = 8080 (application-dev.toml)\n  overridden:\n    8000 (application.toml)\n"
        );

        let programmatic = render_value(&environment(), "feature.debug").expect("value");
        assert_eq!(programmatic, "feature.debug = true (linda.programmatic)\n");
    }

    #[test]
    fn get_masks_credentials_and_rejects_unknown_keys() {
        let rendered = render_value(&environment(), "database.password").expect("value");
        assert_eq!(rendered, "database.password = **** (application.toml)\n");
        assert!(render_value(&environment(), "absent.key").is_err());
    }

    #[test]
    fn parses_set_unset_and_diff_arguments() {
        let options = parse_arguments(&arguments(&[
            "set",
            "server.port",
            "9090",
            "--raw",
            "--dry-run",
            "--profile",
            "prod",
        ]))
        .expect("set");
        assert_eq!(
            options.command,
            ConfigCommand::Set {
                key: "server.port".to_owned(),
                value: Some("9090".to_owned()),
                raw: true,
                dry_run: true,
            }
        );
        assert_eq!(options.profiles, vec!["prod".to_owned()]);

        let options = parse_arguments(&arguments(&["unset", "feature.debug"])).expect("unset");
        assert_eq!(
            options.command,
            ConfigCommand::Set {
                key: "feature.debug".to_owned(),
                value: None,
                raw: false,
                dry_run: false,
            }
        );

        let options = parse_arguments(&arguments(&[
            "diff",
            "../other",
            "--against-profile",
            "prod",
            "--against-profile=local",
            "--json",
        ]))
        .expect("diff");
        assert_eq!(
            options.command,
            ConfigCommand::Diff {
                against: Some(PathBuf::from("../other")),
                against_profiles: vec!["prod".to_owned(), "local".to_owned()],
                json: true,
            }
        );
    }

    #[test]
    fn rejects_invalid_set_unset_and_diff_arguments() {
        assert!(parse_arguments(&arguments(&["set"])).is_err());
        assert!(parse_arguments(&arguments(&["set", "server.port"])).is_err());
        // A flag where the value belongs is a mistake, not a value.
        assert!(parse_arguments(&arguments(&["set", "server.port", "--json"])).is_err());
        assert!(parse_arguments(&arguments(&["unset"])).is_err());
        assert!(parse_arguments(&arguments(&["unset", "key", "--raw"])).is_err());
        assert!(parse_arguments(&arguments(&["show", "--dry-run"])).is_err());
        assert!(parse_arguments(&arguments(&["get", "key", "--against-profile", "dev"])).is_err());
        // `diff` compares two sides, not three.
        assert!(parse_arguments(&arguments(&["diff", "a", "b"])).is_err());
    }

    #[test]
    fn writes_one_file_never_a_set_of_them() {
        assert_eq!(target_file(&[]).expect("base"), "application.toml");
        assert_eq!(
            target_file(&["prod".to_owned()]).expect("profile"),
            "application-prod.toml"
        );
        assert!(target_file(&["dev".to_owned(), "prod".to_owned()]).is_err());
    }

    #[test]
    fn formats_values_the_way_toml_reads_them_back() {
        assert_eq!(format_toml_value("9090", false).expect("integer"), "9090");
        assert_eq!(format_toml_value("-1", false).expect("negative"), "-1");
        assert_eq!(format_toml_value("true", false).expect("boolean"), "true");
        assert_eq!(format_toml_value("0.5", false).expect("float"), "0.5");
        assert_eq!(format_toml_value("1e3", false).expect("exponent"), "1e3");
        assert_eq!(
            format_toml_value("0.0.0.0:8080", false).expect("address"),
            "\"0.0.0.0:8080\""
        );
        // `007` is not a TOML integer, so it stays text instead of breaking the file.
        assert_eq!(format_toml_value("007", false).expect("padding"), "\"007\"");
        assert_eq!(
            format_toml_value("say \"hi\"", false).expect("escaping"),
            "\"say \\\"hi\\\"\""
        );
        // --raw keeps arrays and anything else the user already spelled in TOML.
        assert_eq!(
            format_toml_value("[\"https://app.example.com\"]", true).expect("array"),
            "[\"https://app.example.com\"]"
        );
        assert!(format_toml_value("a\nb", true).is_err());
    }

    #[test]
    fn set_replaces_a_value_and_keeps_the_comment() {
        let document = "[server]\nport = 8080 # the usual one\n";
        let updated = apply_set(document, "server.port", Some("9090")).expect("edit");
        assert_eq!(updated, "[server]\nport = 9090 # the usual one\n");
    }

    #[test]
    fn set_appends_to_the_table_that_owns_the_key() {
        let document =
            "[server]\naddress = \"0.0.0.0:8080\"\n\n[database]\nurl = \"sqlite://petclinic.db\"\n";
        let updated = apply_set(document, "server.port", Some("9090")).expect("edit");
        assert_eq!(
            updated,
            "[server]\naddress = \"0.0.0.0:8080\"\nport = 9090\n\n[database]\nurl = \"sqlite://petclinic.db\"\n"
        );
    }

    #[test]
    fn set_writes_a_dotted_key_before_the_first_table() {
        let document = "[server]\naddress = \"0.0.0.0:8080\"\n";
        let updated = apply_set(document, "feature.debug", Some("true")).expect("edit");
        // Appending after `[server]` would have made it `server.feature.debug`.
        assert_eq!(
            updated,
            "feature.debug = true\n\n[server]\naddress = \"0.0.0.0:8080\"\n"
        );
    }

    #[test]
    fn set_appends_to_a_document_without_tables() {
        let document = "application.name = \"petclinic-rust\"\n";
        let updated = apply_set(document, "server.port", Some("9090")).expect("edit");
        assert_eq!(
            updated,
            "application.name = \"petclinic-rust\"\nserver.port = 9090\n"
        );
    }

    #[test]
    fn set_refuses_to_shadow_an_existing_definition() {
        let table = apply_set("[server]\nport = 8080\n", "server", Some("1")).expect_err("table");
        assert!(table.contains("is a table"), "{table}");
        let value = apply_set("[server]\nport = 8080\n", "server.port.tls", Some("true"))
            .expect_err("value");
        assert!(value.contains("cannot be added"), "{value}");
        let nested = apply_set("feature.debug.level = \"x\"\n", "feature.debug", Some("1"))
            .expect_err("nested");
        assert!(nested.contains("would collide"), "{nested}");
    }

    #[test]
    fn unset_removes_a_key_and_the_table_it_emptied() {
        let document =
            "[server]\naddress = \"0.0.0.0:8080\"\n\n[database]\nurl = \"sqlite://petclinic.db\"\n";
        let updated = apply_set(document, "server.address", None).expect("edit");
        assert_eq!(updated, "[database]\nurl = \"sqlite://petclinic.db\"\n");

        let document = "[server]\naddress = \"0.0.0.0:8080\"\nport = 8080\n";
        let updated = apply_set(document, "server.port", None).expect("edit");
        assert_eq!(updated, "[server]\naddress = \"0.0.0.0:8080\"\n");

        let missing = apply_set("[server]\n", "server.port", None).expect_err("missing");
        assert!(missing.contains("nothing to remove"), "{missing}");
    }

    #[test]
    fn edits_leave_comments_and_blank_lines_alone() {
        let document = "# Petclinic settings\n\n[server]\n# the port the demo uses\nport = 8080\n";
        let updated = apply_set(document, "server.port", Some("9090")).expect("edit");
        assert_eq!(
            updated,
            "# Petclinic settings\n\n[server]\n# the port the demo uses\nport = 9090\n"
        );
    }

    fn comparison() -> (Environment, Environment) {
        let left = EnvironmentBuilder::new()
            .load_str(
                "application.toml",
                "server.port = 8080\ncache.enabled = true\ndatabase.password = \"s3cret\"\n",
            )
            .expect("left")
            .profile("dev")
            .build();
        let right = EnvironmentBuilder::new()
            .load_str(
                "application.toml",
                "server.port = 9090\ncache.ttl-seconds = 60\ndatabase.password = \"other\"\n",
            )
            .expect("right")
            .profile("dev")
            .build();
        (left, right)
    }

    #[test]
    fn write_property_edits_the_file_and_leaves_a_dry_run_alone() {
        let directory = std::env::temp_dir().join(format!(
            "linda-config-set-{}-{}",
            std::process::id(),
            FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("temporary directory");
        std::fs::write(directory.join("application.toml"), "server.port = 8080\n").expect("seed");
        let options = ConfigOptions {
            command: ConfigCommand::Show { json: false },
            directory: directory.clone(),
            profiles: Vec::new(),
        };

        write_property(&options, "server.port", Some("9090"), false, false).expect("write");
        assert_eq!(
            std::fs::read_to_string(directory.join("application.toml")).expect("read"),
            "server.port = 9090\n"
        );

        write_property(&options, "server.port", Some("7070"), false, true).expect("dry run");
        assert_eq!(
            std::fs::read_to_string(directory.join("application.toml")).expect("read"),
            "server.port = 9090\n"
        );

        write_property(&options, "server.port", None, false, false).expect("remove");
        assert_eq!(
            std::fs::read_to_string(directory.join("application.toml")).expect("read"),
            ""
        );
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn diff_reports_what_changed_between_two_projects() {
        let (left, right) = comparison();
        let rendered = render_diff(&left, Path::new("."), &right, Path::new("../other"), false);

        assert!(rendered.starts_with("Comparing . [dev] with ../other [dev]:\n"));
        assert!(
            rendered.contains("- cache.enabled = true (application.toml)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("+ cache.ttl-seconds = 60 (application.toml)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("~ server.port: 8080 (application.toml) -> 9090 (application.toml)"),
            "{rendered}"
        );
        assert!(rendered.contains("1 added, 1 removed, 2 changed, 0 unchanged"));
        // Comparing two projects never prints a credential.
        assert!(!rendered.contains("s3cret"));
        assert!(rendered.contains("database.password: ****"));
    }

    #[test]
    fn diff_reports_an_empty_comparison_and_profile_changes() {
        let (left, _) = comparison();
        let same = render_diff(&left, Path::new("."), &left, Path::new("."), false);
        assert!(
            same.contains("no differences across 3 properties"),
            "{same}"
        );

        let right = EnvironmentBuilder::new()
            .load_str(
                "application.toml",
                "server.port = 8080\ncache.enabled = true\ndatabase.password = \"s3cret\"\n",
            )
            .expect("right")
            .profile("dev")
            .profile("prod")
            .build();
        let rendered = render_diff(&left, Path::new("."), &right, Path::new("."), false);
        assert!(
            rendered.contains("profiles: [dev] -> [dev, prod]"),
            "{rendered}"
        );
        assert!(
            rendered.contains("no differences across 3 properties"),
            "{rendered}"
        );
    }

    #[test]
    fn diff_json_matches_the_text_report() {
        let (left, right) = comparison();
        let rendered = render_diff(&left, Path::new("."), &right, Path::new("../other"), true);

        assert!(rendered.starts_with("{\"left\":{\"label\":\". [dev]\",\"profiles\":[\"dev\"]}"));
        assert!(rendered.contains(
            "\"added\":[{\"key\":\"cache.ttl-seconds\",\"value\":\"60\",\"origin\":\"application.toml\"}]"
        ));
        assert!(rendered.contains(
            "\"removed\":[{\"key\":\"cache.enabled\",\"value\":\"true\",\"origin\":\"application.toml\"}]"
        ));
        assert!(rendered.contains(
            "\"changed\":[{\"key\":\"database.password\",\"left\":\"****\",\"right\":\"****\",\"leftOrigin\":\"application.toml\",\"rightOrigin\":\"application.toml\"}"
        ));
        assert!(rendered.contains("\"unchanged\":0}"));
        assert!(rendered.ends_with("}\n"));
        assert!(!rendered.contains("s3cret"));
    }

    /// A project directory with files, a `.env` included, for the export tests.
    fn exported_project(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "linda-config-{label}-{}-{}",
            std::process::id(),
            FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("temporary directory");
        std::fs::write(
            directory.join("application.toml"),
            "[application]\nname = \"demo\"\n\n[server]\naddress = \"0.0.0.0:8080\"\n\n[cache]\ndefault-ttl = \"30s\"\n\n[database]\nurl = \"sqlite://file.db\"\npassword = \"s3cret\"\n\n[logging]\nmax_size = 1024\n",
        )
        .expect("base file");
        std::fs::write(
            directory.join("application-dev.toml"),
            "[logging]\nlevel = \"debug\"\n",
        )
        .expect("profile file");
        std::fs::write(directory.join(".env"), "LINDA_SERVER__PORT=\"9000\"\n")
            .expect("dotenv file");
        directory
    }

    fn export_options(directory: &Path) -> ConfigOptions {
        ConfigOptions {
            command: ConfigCommand::Export {
                format: ExportFormat::Env,
                include_secrets: false,
                output: None,
                force: false,
            },
            directory: directory.to_path_buf(),
            profiles: vec!["dev".to_owned()],
        }
    }

    #[test]
    fn parses_export_flags_and_rejects_them_elsewhere() {
        let options = parse_arguments(&arguments(&["export"])).expect("export");
        assert_eq!(
            options.command,
            ConfigCommand::Export {
                format: ExportFormat::Env,
                include_secrets: false,
                output: None,
                force: false,
            }
        );

        let options = parse_arguments(&arguments(&[
            "export",
            "--format=toml",
            "--output",
            "frozen.toml",
            "--force",
            "--include-secrets",
            "--directory",
            "services/api",
        ]))
        .expect("export with flags");
        assert_eq!(
            options.command,
            ConfigCommand::Export {
                format: ExportFormat::Toml,
                include_secrets: true,
                output: Some(PathBuf::from("frozen.toml")),
                force: true,
            }
        );
        assert_eq!(options.directory, PathBuf::from("services/api"));

        for (arguments_under_test, expected) in [
            (
                vec!["export", "--format", "yaml"],
                "unknown `--format` value",
            ),
            (vec!["export", "--format"], "`--format` needs"),
            (
                vec!["show", "--format", "toml"],
                "only applies to `config export`",
            ),
            (vec!["show", "--force"], "only applies to `config export`"),
            (
                vec!["get", "server.port", "--output", "x"],
                "only applies to `config export`",
            ),
            (
                vec!["set", "server.port", "9000", "--include-secrets"],
                "only applies to `config export`",
            ),
            (
                vec!["set", "server.port", "--force"],
                "`config set` needs a value",
            ),
        ] {
            let error = parse_arguments(&arguments(&arguments_under_test))
                .expect_err(&format!("{arguments_under_test:?} must be rejected"));
            assert!(
                error.to_string().contains(expected),
                "{arguments_under_test:?}: {} does not mention {expected}",
                error
            );
        }
    }

    #[test]
    fn export_round_trips_the_effective_configuration_as_dotenv() {
        let directory = exported_project("export-env");
        let options = export_options(&directory);
        let environment = load_environment(&options).expect("load project");

        let rendered = render_export(&environment, &options, ExportFormat::Env, true);

        // One line per property, in key order, with the names the reader maps back.
        assert!(rendered
            .content
            .starts_with("# Effective configuration of "));
        assert!(rendered.content.contains("profiles [dev]"));
        assert!(rendered
            .content
            .contains("LINDA_APPLICATION__NAME=\"demo\""));
        assert!(rendered
            .content
            .contains("LINDA_CACHE__DEFAULT-TTL=\"30s\""));
        assert!(rendered
            .content
            .contains("LINDA_DATABASE__PASSWORD=\"s3cret\""));
        // `.env` is a source like any other, and the value it provided is here too.
        assert!(rendered.content.contains("LINDA_SERVER__PORT=\"9000\""));
        assert!(rendered.content.contains("LINDA_LOGGING__LEVEL=\"debug\""));

        let assignments = rendered
            .content
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>();
        // Every property but the one with no variable name (asserted below).
        assert_eq!(assignments.len(), environment.properties().len() - 1);
        let mut sorted = assignments.clone();
        sorted.sort();
        assert_eq!(assignments, sorted, "the export is in key order");

        // The document is exactly the input the loader takes: read it as a
        // process environment and every winning value comes back.
        let variables = linda_core::dotenv::parse(&rendered.content).expect("valid `.env`");
        let empty = std::env::temp_dir().join(format!(
            "linda-config-replay-{}-{}",
            std::process::id(),
            FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty).expect("empty directory");
        let replayed = Environment::from_directory_with_variables(
            &empty,
            Vec::<String>::new(),
            variables.into_iter().collect::<Vec<_>>(),
        )
        .expect("replay the export");
        // Everything comes back except the key with no variable form, asserted
        // right after: the export is exact for every property it can express.
        let mut expected = environment.properties().clone();
        assert_eq!(expected.remove("logging.max_size").as_deref(), Some("1024"));
        assert_eq!(replayed.properties(), &expected);
        // The property with an underscore has no variable name, so it is the one
        // thing the `.env` cannot carry: reported, listed in the file, and skipped.
        assert_eq!(rendered.warnings.len(), 1);
        assert!(rendered.warnings[0].contains("logging.max_size"));
        assert!(rendered.content.contains("# skipped: logging.max_size"));
        assert!(!rendered.content.contains("LINDA_LOGGING__MAX_SIZE"));
        assert!(!replayed.properties().contains_key("logging.max_size"));

        std::fs::remove_dir_all(&directory).expect("clean project");
        std::fs::remove_dir_all(&empty).expect("clean replay directory");
    }

    #[test]
    fn export_masks_credentials_unless_asked_otherwise() {
        let directory = exported_project("export-masked");
        let options = export_options(&directory);
        let environment = load_environment(&options).expect("load project");

        let rendered = render_export(&environment, &options, ExportFormat::Env, false);

        assert!(rendered
            .content
            .contains("LINDA_DATABASE__PASSWORD=\"****\""));
        assert!(!rendered.content.contains("s3cret"));
        assert!(rendered
            .warnings
            .iter()
            .any(|warning| warning.contains("database.password")
                && warning.contains("--include-secrets")));

        // The TOML shape masks the same way and says so in the header.
        let toml = render_export(&environment, &options, ExportFormat::Toml, true);
        assert!(toml.content.contains("database.password = \"s3cret\""));
        assert!(toml.content.contains("keep this file out of Git"));
        assert!(toml.content.contains("cache.default-ttl = \"30s\""));
        assert!(toml.content.contains("application.name = \"demo\""));

        std::fs::remove_dir_all(&directory).expect("clean project");
    }

    #[test]
    fn the_toml_export_reads_back_as_the_same_properties() {
        let directory = exported_project("export-toml");
        let options = export_options(&directory);
        let environment = load_environment(&options).expect("load project");

        let rendered = render_export(&environment, &options, ExportFormat::Toml, true);
        assert!(rendered.warnings.is_empty(), "TOML can express every key");

        // Dotted keys and quoted values: the document is a flat TOML file the same
        // loader reads back, so nothing is lost on the way — not even the key with
        // an underscore or the one with a hyphen.
        let reloaded = EnvironmentBuilder::new()
            .load_str("export.toml", &rendered.content)
            .expect("valid TOML")
            .build();
        assert_eq!(reloaded.properties(), environment.properties());
        assert!(rendered.content.contains("logging.max_size = \"1024\""));

        std::fs::remove_dir_all(&directory).expect("clean project");
    }

    #[test]
    fn the_toml_export_quotes_keys_that_would_conflict() {
        // `logging.level` and `logging.level.root` cannot both be dotted keys: the
        // first would be a string and a table. Quoted whole, each is one flat key,
        // which is what the loader reads back.
        let environment = EnvironmentBuilder::new()
            .property("logging.level", "debug")
            .property("logging.level.root", "DEBUG")
            .property("server.port", "8080")
            .build();
        let options = ConfigOptions {
            command: ConfigCommand::Export {
                format: ExportFormat::Toml,
                include_secrets: false,
                output: None,
                force: false,
            },
            directory: PathBuf::from("."),
            profiles: Vec::new(),
        };

        let rendered = render_export(&environment, &options, ExportFormat::Toml, true);

        assert!(rendered.content.contains("\"logging.level\" = \"debug\""));
        assert!(rendered
            .content
            .contains("\"logging.level.root\" = \"DEBUG\""));
        assert!(rendered.content.contains("server.port = \"8080\""));
        let reloaded = EnvironmentBuilder::new()
            .load_str("export.toml", &rendered.content)
            .expect("valid TOML")
            .build();
        assert_eq!(reloaded.properties(), environment.properties());
    }

    #[test]
    fn export_writes_a_file_and_refuses_to_clobber_one() {
        let directory = exported_project("export-output");
        let options = export_options(&directory);
        let environment = load_environment(&options).expect("load project");
        let rendered = render_export(&environment, &options, ExportFormat::Env, true);
        let destination = directory.join(".env.exported");

        write_export(&rendered.content, Some(&destination), false).expect("write the export");
        assert_eq!(
            std::fs::read_to_string(&destination).expect("read the export"),
            rendered.content
        );

        let error = write_export("LINDA_OTHER=\"1\"\n", Some(&destination), false)
            .expect_err("an existing file is not overwritten silently");
        assert!(error.to_string().contains("already exists"));
        assert!(error.to_string().contains("--force"));
        assert_eq!(
            std::fs::read_to_string(&destination).expect("read the export"),
            rendered.content,
            "the refused write left the file alone"
        );

        write_export("LINDA_OTHER=\"1\"\n", Some(&destination), true).expect("forced write");
        assert_eq!(
            std::fs::read_to_string(&destination).expect("read the export"),
            "LINDA_OTHER=\"1\"\n"
        );

        std::fs::remove_dir_all(&directory).expect("clean project");
    }

    #[test]
    fn the_export_command_writes_what_it_renders() {
        let directory = exported_project("export-command");
        let destination = directory.join("frozen.env");

        run_command(&arguments(&[
            "export",
            "--directory",
            directory.to_str().expect("the temporary path is UTF-8"),
            "--profile",
            "dev",
            "--include-secrets",
            "--output",
            destination.to_str().expect("the destination is UTF-8"),
        ]))
        .expect("export to a file");

        let written = std::fs::read_to_string(&destination).expect("read the export");
        assert!(written.contains("LINDA_DATABASE__PASSWORD=\"s3cret\""));
        assert!(written.contains("LINDA_CACHE__DEFAULT-TTL=\"30s\""));
        assert!(written.contains("# skipped: logging.max_size"));
        // A second run without `--force` refuses, and the file stays as it was.
        let error = run_command(&arguments(&[
            "export",
            "--directory",
            directory.to_str().expect("the temporary path is UTF-8"),
            "--output",
            destination.to_str().expect("the destination is UTF-8"),
        ]))
        .expect_err("an existing output is not overwritten");
        assert!(error.to_string().contains("already exists"));
        assert_eq!(
            std::fs::read_to_string(&destination).expect("read the export"),
            written
        );

        std::fs::remove_dir_all(&directory).expect("clean project");
    }

    #[test]
    fn the_default_profile_matches_a_generated_project() {
        assert_eq!(selected_profiles(&[], false), vec!["dev".to_owned()]);
        assert!(selected_profiles(&[], true).is_empty());
        assert_eq!(
            selected_profiles(&["prod".to_owned()], true),
            vec!["prod".to_owned()]
        );
    }
}
