use std::collections::hash_map::DefaultHasher;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VALID_STARTERS: &[&str] = &[
    "web",
    "data",
    "data-sqlx",
    "security",
    "actuator",
    "actuator-sqlx",
    "test",
];
static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

const USAGE: &str = "cargo-linda — Linda project tools\n\n\
USAGE:\n\
  cargo linda new <name> [--starters web,data,data-sqlx,security,actuator,actuator-sqlx,test] [--path <dir>]\n\
  cargo linda run [--no-watch] [-- <cargo run arguments>]\n\
  cargo linda migrate add <name>\n\
  cargo linda migrate run\n\
  cargo linda --version\n";

fn main() -> ExitCode {
    match run_cli(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cargo-linda: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_cli(mut arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    // Cargo plugin invocation normally strips the subcommand, while direct
    // `cargo-linda linda ...` invocation may pass it through.
    if arguments
        .first()
        .is_some_and(|argument| argument == "linda")
    {
        arguments.remove(0);
    }
    match arguments.first().map(String::as_str) {
        Some("new") => create_project_command(&arguments[1..]),
        Some("run") => run_command(&arguments[1..]),
        Some("migrate") => migrate_command(&arguments[1..]),
        Some("--version") | Some("-V") | Some("version") => {
            println!("cargo-linda {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(command) => Err(input_error(format!(
            "unknown command `{command}`\n\n{USAGE}"
        ))),
    }
}

fn create_project_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let Some(name) = arguments.first() else {
        return Err(input_error("`new` requires a project name"));
    };
    validate_project_name(name)?;

    let mut starters = vec!["web".to_owned()];
    let mut explicit_path = None;
    let mut index = 1;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--starters" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--starters` requires a comma-separated list"))?;
                starters = parse_starters(value)?;
            }
            "--path" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                explicit_path = Some(PathBuf::from(value));
            }
            option => return Err(input_error(format!("unexpected option `{option}`"))),
        }
        index += 1;
    }

    let destination = match explicit_path {
        Some(path) => path,
        None => std::env::current_dir()?.join(name),
    };
    scaffold_project(name, &destination, &starters)?;
    println!(
        "Created Linda application `{name}` at {}",
        destination.display()
    );
    println!("Next: cd {} && cargo run", destination.display());
    Ok(())
}

fn parse_starters(value: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut starters: Vec<String> = Vec::new();
    for starter in value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if !VALID_STARTERS.contains(&starter) {
            return Err(input_error(format!(
                "unknown starter `{starter}` (available: {})",
                VALID_STARTERS.join(", ")
            )));
        }
        if !starters.iter().any(|selected| selected.as_str() == starter) {
            starters.push(starter.to_owned());
        }
    }
    Ok(starters)
}

fn validate_project_name(name: &str) -> Result<(), Box<dyn Error>> {
    let mut characters = name.chars();
    let valid_first = characters
        .next()
        .is_some_and(|character| character.is_ascii_alphanumeric());
    if !valid_first
        || !characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
    {
        return Err(input_error(concat!(
            "project names must start with an ASCII letter or digit and contain only ",
            "letters, digits, `-` or `_`",
        )));
    }
    Ok(())
}

fn local_linda_package_path() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|directory| directory.join("crates/linda"))
        .find(|package| package.join("Cargo.toml").is_file())
}

fn toml_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn scaffold_project(name: &str, destination: &Path, starters: &[String]) -> io::Result<()> {
    if destination.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("destination `{}` already exists", destination.display()),
        ));
    }
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir_all(destination.join("src"))?;
    let feature_list = starters
        .iter()
        .map(|starter| format!("\"{starter}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let linda_source = match local_linda_package_path() {
        Some(path) => {
            let normalized_path = path.to_string_lossy().replace('\\', "/");
            format!("path = \"{}\"", toml_string(&normalized_path))
        }
        None => format!("version = \"{}\"", env!("CARGO_PKG_VERSION")),
    };
    let cargo_toml = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
linda = {{ {linda_source}, default-features = false, features = [{feature_list}] }}

[workspace]
"#
    );
    fs::write(destination.join("Cargo.toml"), cargo_toml)?;
    fs::write(destination.join("src/main.rs"), project_main(starters))?;
    let has_sqlx_data = starters
        .iter()
        .any(|starter| matches!(starter.as_str(), "data-sqlx" | "actuator-sqlx"));
    let mut application_config = format!(
        "[application]\nname = \"{name}\"\n\n[server]\naddress = \"0.0.0.0:8080\"\n"
    );
    if has_sqlx_data {
        application_config.push_str("\n[database]\nurl = \"sqlite::memory:\"\n");
    }
    fs::write(destination.join("application.toml"), application_config)?;
    fs::write(
        destination.join("application-dev.toml"),
        "[application]\nprofile = \"dev\"\n\n[logging]\nlevel = \"debug\"\n",
    )?;
    fs::write(destination.join(".gitignore"), "/target\n.env\n")?;
    let mut readme = format!(
        "# {name}\n\nGenerated with `cargo-linda`.\n\n\
Run with `cargo run` or `cargo linda run` for restart-on-change development.\n"
    );
    if has_sqlx_data {
        readme.push_str(
            "\nSQLx uses `database.url` from `application.toml` (default `sqlite::memory:`); `LINDA_DATABASE_URL` overrides it.\n",
        );
    }
    if starters
        .iter()
        .any(|starter| starter.as_str() == "actuator-sqlx")
    {
        readme.push_str(
            "The generated Actuator health check probes this configured database.\n",
        );
    }
    fs::write(destination.join("README.md"), readme)?;
    Ok(())
}

fn project_main(starters: &[String]) -> String {
    let has_sqlx_actuator = starters
        .iter()
        .any(|starter| starter.as_str() == "actuator-sqlx");
    let has_actuator = has_sqlx_actuator
        || starters
            .iter()
            .any(|starter| starter.as_str() == "actuator");
    let has_web = has_actuator || starters.iter().any(|starter| starter.as_str() == "web");
    let mut source = String::from(
        r#"use linda::linda_application;
use linda::core::Environment;

#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let profiles = if std::env::var_os("LINDA_PROFILE").is_some() {
        Vec::new()
    } else {
        vec![String::from("dev")]
    };
    let environment = Environment::from_directory(".", profiles)?;
"#,
    );
    if has_web {
        source.push_str(
            r#"    let router = linda::web::Router::new()
        .route("/", linda::web::get(|| async { "Linda is ready" }));
"#,
        );
        if has_sqlx_actuator {
            source.push_str(
                r#"    let database_url = environment.get_or("database.url", "sqlite::memory:");
    let database = linda::data::SqliteDatabase::connect(&database_url, 5).await?;
    let actuator = linda::Actuator::new()
        .with_health_check(linda::SqliteHealthCheck::new(database))?;
    let router = router.merge(actuator.router());
"#,
            );
        } else if has_actuator {
            source.push_str("    let router = router.merge(linda::Actuator::new().router());\n");
        }
        source.push_str(
            r#"    let address: std::net::SocketAddr = environment
        .get_or("server.address", "0.0.0.0:8080")
        .parse()?;
    linda::WebApplication::from_router(router).serve(address).await?;
    Ok(())
}
"#,
        );
    } else {
        source.push_str(
            r#"    let context = linda::core::ApplicationContext::new(environment);
    context.start()?;
    println!("Linda application context started");
    Ok(())
}
"#,
        );
    }
    source
}

fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut watch = true;
    let mut cargo_arguments = Vec::new();
    let mut forward = false;
    for argument in arguments {
        if forward {
            cargo_arguments.push(argument.clone());
        } else if argument == "--" {
            cargo_arguments.push(argument.clone());
            forward = true;
        } else if argument == "--no-watch" {
            watch = false;
        } else {
            cargo_arguments.push(argument.clone());
        }
    }
    if !watch {
        return run_once(&cargo_arguments);
    }

    SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);
    ctrlc::set_handler(|| SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst))
        .map_err(|error| input_error(format!("failed to install Ctrl-C handler: {error}")))?;

    let mut signature = source_signature(&std::env::current_dir()?)?;
    loop {
        if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
            return Ok(());
        }
        println!("Starting application (watching Rust, TOML, and Cargo.lock files)…");
        let mut child = spawn_cargo_run(&cargo_arguments)?;
        let mut changed_during_run = false;
        loop {
            if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
                terminate_child_tree(&mut child);
                return Ok(());
            }
            if let Some(status) = child.try_wait()? {
                if status.success() {
                    return Ok(());
                }
                eprintln!("Application exited with {status}; waiting for a source change…");
                break;
            }
            thread::sleep(Duration::from_millis(500));
            if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
                terminate_child_tree(&mut child);
                return Ok(());
            }
            let current = source_signature(&std::env::current_dir()?)?;
            if current != signature {
                terminate_child_tree(&mut child);
                signature = current;
                changed_during_run = true;
                println!("Source changed; restarting application…");
                break;
            }
        }

        if !changed_during_run {
            loop {
                thread::sleep(Duration::from_millis(500));
                if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
                    return Ok(());
                }
                let current = source_signature(&std::env::current_dir()?)?;
                if current != signature {
                    signature = current;
                    println!("Source changed; retrying cargo run…");
                    break;
                }
            }
        }
    }
}

fn run_once(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let status = Command::new("cargo").arg("run").args(arguments).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(input_error(format!("`cargo run` exited with {status}")))
    }
}

fn spawn_cargo_run(arguments: &[String]) -> io::Result<Child> {
    let mut command = Command::new("cargo");
    command
        .arg("run")
        .args(arguments)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    configure_process_group(&mut command);
    command.spawn()
}

#[cfg(unix)]
fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // Isolating the development child lets the watcher terminate both Cargo
    // and the application process when restarting after an edit.
    unsafe {
        command.pre_exec(|| {
            if libc::setpgid(0, 0) == -1 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
}

#[cfg(not(unix))]
fn configure_process_group(_command: &mut Command) {}

fn terminate_child_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let process_group = child.id() as i32;
        // Signal the entire isolated process group, including the app launched by Cargo.
        unsafe {
            libc::kill(-process_group, libc::SIGTERM);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let _ = child.try_wait();
            if !process_group_exists(process_group) {
                break;
            }
            if std::time::Instant::now() >= deadline {
                unsafe {
                    libc::kill(-process_group, libc::SIGKILL);
                }
                let _ = child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = child.kill();
    }
    let _ = child.wait();
}

#[cfg(unix)]
fn process_group_exists(process_group: i32) -> bool {
    let result = unsafe { libc::kill(-process_group, 0) };
    result == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn source_signature(root: &Path) -> io::Result<u64> {
    let mut files = Vec::new();
    collect_sources(root, &mut files)?;
    files.sort();
    let mut hasher = DefaultHasher::new();
    for path in files {
        path.hash(&mut hasher);
        let metadata = fs::metadata(&path)?;
        metadata.len().hash(&mut hasher);
        metadata
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .hash(&mut hasher);
        fs::read(&path)?.hash(&mut hasher);
    }
    Ok(hasher.finish())
}

fn collect_sources(directory: &Path, output: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if should_skip_directory(&name) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_sources(&path, output)?;
        } else if file_type.is_file() && is_watched_file(&path) {
            output.push(path);
        }
    }
    Ok(())
}

fn should_skip_directory(name: &OsStr) -> bool {
    matches!(name.to_str(), Some("target" | ".git" | ".idea" | ".vscode"))
}

fn is_watched_file(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(OsStr::to_str),
        Some("Cargo.toml" | "Cargo.lock")
    ) || path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension == "rs" || extension == "toml")
}

fn migrate_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    match arguments {
        [action, name] if action == "add" => create_migration(name),
        [action] if action == "run" => {
            let status = Command::new("sqlx")
                .args(["migrate", "run"])
                .status()
                .map_err(sqlx_cli_spawn_error)?;
            if status.success() {
                Ok(())
            } else {
                Err(input_error(format!(
                    "`sqlx migrate run` exited with {status}"
                )))
            }
        }
        _ => Err(input_error(
            "use `cargo linda migrate add <name>` or `cargo linda migrate run`",
        )),
    }
}

fn sqlx_cli_spawn_error(error: io::Error) -> Box<dyn Error> {
    if error.kind() == io::ErrorKind::NotFound {
        input_error(concat!(
            "`sqlx` CLI is required for `cargo linda migrate run`; install it with `",
            "cargo install sqlx-cli --no-default-features --features sqlite`",
        ))
    } else {
        Box::new(error)
    }
}

fn create_migration(name: &str) -> Result<(), Box<dyn Error>> {
    let safe_name = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned();
    if safe_name.is_empty() {
        return Err(input_error(
            "migration name must contain an ASCII letter or digit",
        ));
    }
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = create_migration_file(Path::new("migrations"), &safe_name, timestamp)?;
    println!("Created migration {}", path.display());
    Ok(())
}

fn create_migration_file(
    directory: &Path,
    safe_name: &str,
    timestamp: u128,
) -> io::Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let mut version = next_migration_version(directory, timestamp)?;
    loop {
        let path = directory.join(format!("{version}_{safe_name}.sql"));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                version = version.checked_add(1).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "migration version space exhausted",
                    )
                })?;
                continue;
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = file.write_all(
            b"-- Add your migration SQL below.\n-- SQLx runs this file in a transaction by default.\n\n",
        ) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
}

fn next_migration_version(directory: &Path, timestamp: u128) -> io::Result<u128> {
    let mut next_version = timestamp;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() || path.extension().and_then(OsStr::to_str) != Some("sql")
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
            continue;
        };
        let Some((version, _)) = stem.split_once('_') else {
            continue;
        };
        let Ok(version) = version.parse::<u128>() else {
            continue;
        };
        let following_version = version.checked_add(1).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "migration version space exhausted",
            )
        })?;
        next_version = next_version.max(following_version);
    }
    Ok(next_version)
}

fn input_error(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::new(io::ErrorKind::InvalidInput, message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_versions_are_unique_and_existing_files_are_preserved() {
        let directory = tempfile::tempdir().expect("temporary migrations directory");
        let first = create_migration_file(directory.path(), "add_users", 1_000)
            .expect("create first migration");
        let first_contents = fs::read(&first).expect("read first migration");
        let second = create_migration_file(directory.path(), "add_posts", 1_000)
            .expect("create second migration");
        let third = create_migration_file(directory.path(), "add_users", 1_000)
            .expect("create another migration with the same name");

        let migration_version = |path: &Path| {
            path.file_stem()
                .and_then(OsStr::to_str)
                .and_then(|stem| stem.split_once('_'))
                .and_then(|(version, _)| version.parse::<u128>().ok())
                .expect("numeric SQLx migration version")
        };
        assert_ne!(migration_version(&first), migration_version(&second));
        assert_ne!(migration_version(&first), migration_version(&third));
        assert_ne!(first, third);
        assert_eq!(
            fs::read(&first).expect("read original migration"),
            first_contents
        );
    }

    #[test]
    fn parses_starters_and_deduplicates_them() {
        assert_eq!(
            parse_starters("web,data-sqlx,web").expect("starters"),
            vec![String::from("web"), String::from("data-sqlx")]
        );
        assert_eq!(
            parse_starters("actuator-sqlx").expect("SQLx actuator starter"),
            vec![String::from("actuator-sqlx")]
        );
        assert!(parse_starters("web,unknown").is_err());
    }

    #[test]
    fn reports_how_to_install_sqlx_cli_when_it_is_missing() {
        let error = sqlx_cli_spawn_error(io::Error::new(
            io::ErrorKind::NotFound,
            "executable was not found",
        ));

        assert!(error.to_string().contains("cargo linda migrate run"));
        assert!(error
            .to_string()
            .contains("cargo install sqlx-cli --no-default-features --features sqlite"));
    }

    #[test]
    fn input_error_preserves_invalid_input_kind_when_boxed() {
        let error = input_error("invalid input");

        assert_eq!(error.to_string(), "invalid input");
        assert_eq!(
            error
                .downcast_ref::<io::Error>()
                .expect("input error type")
                .kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn validates_project_names_without_path_traversal() {
        assert!(validate_project_name("petclinic-rust").is_ok());
        assert!(validate_project_name("../outside").is_err());
        assert!(validate_project_name("").is_err());
    }

    #[test]
    fn hot_reload_tracks_sources_and_lockfiles_but_ignores_target() {
        let directory = tempfile::tempdir().expect("temporary project directory");
        let root = directory.path();
        fs::create_dir_all(root.join("src")).expect("source directory");
        fs::write(root.join("Cargo.toml"), "[package]\n").expect("manifest");
        fs::write(root.join("Cargo.lock"), "version = 3\n").expect("lockfile");
        fs::write(root.join("src/main.rs"), "fn main() {}\n").expect("source");
        let initial_signature = source_signature(root).expect("initial signature");

        fs::create_dir_all(root.join("target")).expect("target directory");
        fs::write(root.join("target/ignored.rs"), "changed\n").expect("build artifact");
        assert_eq!(
            source_signature(root).expect("signature after build artifact"),
            initial_signature
        );

        fs::write(root.join("Cargo.lock"), "version = 4\n").expect("updated lockfile");
        let lock_signature = source_signature(root).expect("signature after lockfile change");
        assert_ne!(lock_signature, initial_signature);

        fs::write(
            root.join("src/main.rs"),
            "fn main() { println!(\"reload\"); }\n",
        )
        .expect("updated source");
        assert_ne!(
            source_signature(root).expect("signature after source change"),
            lock_signature
        );
    }

    #[cfg(unix)]
    #[test]
    fn terminate_child_tree_kills_processes_that_ignore_sigterm() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let ready = directory.path().join("ready");
        let mut command = Command::new("sh");
        command
            .args(["-c", "trap '' TERM; : > \"$1\"; sleep 4 & wait", "sh"])
            .arg(&ready);
        configure_process_group(&mut command);
        let mut child = command
            .spawn()
            .expect("spawn signal-ignoring process group");
        let readiness_deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !ready.is_file() && std::time::Instant::now() < readiness_deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ready.is_file(), "child process did not become ready");

        let started = std::time::Instant::now();
        terminate_child_tree(&mut child);

        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn hot_reload_detects_same_size_content_changes_without_mtime_changes() {
        let directory = tempfile::tempdir().expect("temporary project directory");
        let source = directory.path().join("main.rs");
        fs::write(&source, "fn first() {}\n").expect("initial source");
        let modified = fs::metadata(&source)
            .expect("source metadata")
            .modified()
            .expect("source modification time");
        let initial_signature = source_signature(directory.path()).expect("initial signature");

        fs::write(&source, "fn other() {}\n").expect("updated source");
        fs::OpenOptions::new()
            .write(true)
            .open(&source)
            .expect("open source for timestamp update")
            .set_times(std::fs::FileTimes::new().set_modified(modified))
            .expect("restore source modification time");
        let updated_metadata = fs::metadata(&source).expect("updated source metadata");
        assert_eq!(updated_metadata.len(), 14);
        assert_eq!(
            updated_metadata.modified().expect("modification time"),
            modified
        );

        assert_ne!(
            source_signature(directory.path()).expect("updated signature"),
            initial_signature
        );
    }

    #[test]
    fn scaffolds_a_working_web_application() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let project_path = directory.path().join("demo-app");
        let starters = ["web".to_owned(), "data-sqlx".to_owned()];
        scaffold_project("demo-app", &project_path, &starters).expect("scaffold");
        let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
        let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
        assert!(manifest.contains("features = [\"web\", \"data-sqlx\"]"));
        assert!(manifest.contains("[workspace]"));
        if let Some(linda_path) = local_linda_package_path() {
            let linda_path = linda_path.to_string_lossy().replace('\\', "/");
            assert!(manifest.contains(&format!("path = \"{linda_path}\"")));
        } else {
            assert!(manifest.contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))));
        }
        assert!(main.contains("WebApplication::from_router"));
        assert!(main.contains("Environment::from_directory"));
        assert!(main.contains("var_os(\"LINDA_PROFILE\")"));
        let address_setting = "get_or(\"server.address\", \"0.0.0.0:8080\")";
        assert!(main.contains(address_setting));
        assert!(scaffold_project("demo-app", &project_path, &[]).is_err());
    }

    #[test]
    fn scaffolds_non_web_application_with_file_environment() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let project_path = directory.path().join("worker-app");
        scaffold_project("worker-app", &project_path, &["security".to_owned()])
            .expect("scaffold");

        let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");

        assert!(main.contains("Environment::from_directory"));
        assert!(main.contains("ApplicationContext::new(environment)"));
        assert!(!main.contains("linda::web::Router"));
    }

    #[test]
    fn scaffolds_sqlx_actuator_health_check_without_a_separate_actuator_flag() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let project_path = directory.path().join("sqlite-app");
        scaffold_project("sqlite-app", &project_path, &["actuator-sqlx".to_owned()])
            .expect("scaffold");
        let manifest = fs::read_to_string(project_path.join("Cargo.toml")).expect("manifest");
        let main = fs::read_to_string(project_path.join("src/main.rs")).expect("main");
        let readme = fs::read_to_string(project_path.join("README.md")).expect("README");

        assert!(manifest.contains("features = [\"actuator-sqlx\"]"));
        assert!(readme.contains("LINDA_DATABASE_URL"));
        assert!(readme.contains("database.url"));
        assert!(readme.contains("sqlite::memory:"));
        let application = fs::read_to_string(project_path.join("application.toml"))
            .expect("application configuration");
        assert!(application.contains("[database]"));
        assert!(application.contains("url = \"sqlite::memory:\""));
        let database_url_setting = "environment.get_or(\"database.url\", \"sqlite::memory:\")";
        assert!(main.contains(database_url_setting));
        assert!(main.contains("SqliteDatabase::connect"));
        assert!(main.contains("SqliteHealthCheck::new(database)"));
        assert!(main.contains("router.merge(actuator.router())"));
    }
}
