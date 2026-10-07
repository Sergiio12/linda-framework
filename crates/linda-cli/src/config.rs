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
//! ```
//!
//! `--directory <dir>` reads another project and `--profile <name>` adds a
//! profile file; without either, the command behaves like a generated project:
//! `dev` is loaded unless `LINDA_PROFILE` already selects profiles.

use crate::error::input_error;
use linda_core::{masked_value, Environment};
use std::error::Error;
use std::path::PathBuf;

/// What `cargo linda config` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ConfigCommand {
    /// Lists every source with the values it provides.
    Show { json: bool },
    /// Prints the winning value of one key and the values it overrode.
    Get { key: String },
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

const USAGE: &str = "Usage: cargo linda config <show|get> [options]\n\
\n\
  cargo linda config show [--json] [--directory <dir>] [--profile <name>]\n\
  cargo linda config get <key> [--directory <dir>] [--profile <name>]\n\
\n\
Options:\n\
  --directory <dir>  Project directory to read (default: the current one)\n\
  --profile <name>   Load `application-<name>.toml` as well; repeatable\n\
  --json             Print the /actuator/env payload instead of a table\n";

/// Reads the `config` arguments.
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
                ConfigCommand::Show { json } => *json = true,
                ConfigCommand::Get { .. } => {
                    return Err(input_error("`--json` only applies to `config show`"))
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

/// Runs `cargo linda config`, printing the report to stdout.
pub(super) fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let options = parse_arguments(arguments)?;
    let environment = load_environment(&options)?;
    match &options.command {
        ConfigCommand::Show { json: false } => print!("{}", render_sources(&environment)),
        ConfigCommand::Show { json: true } => print!("{}", render_json(&environment)),
        ConfigCommand::Get { key } => print!("{}", render_value(&environment, key)?),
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
    fn the_default_profile_matches_a_generated_project() {
        assert_eq!(selected_profiles(&[], false), vec!["dev".to_owned()]);
        assert!(selected_profiles(&[], true).is_empty());
        assert_eq!(
            selected_profiles(&["prod".to_owned()], true),
            vec!["prod".to_owned()]
        );
    }
}
