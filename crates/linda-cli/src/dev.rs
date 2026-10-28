use crate::error::input_error;
use crate::qr::print_panel;
use linda_core::qr::{ErrorCorrection, QrRequest};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Arguments of `linda run` split into what the watcher honours and what Cargo
/// receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RunOptions {
    pub(super) watch: bool,
    pub(super) cargo_arguments: Vec<String>,
    pub(super) qr: QrRequest,
}

/// Reads the Linda flags, leaving everything else for `cargo run`.
pub(super) fn parse_arguments(arguments: &[String]) -> Result<RunOptions, Box<dyn Error>> {
    let mut options = RunOptions {
        watch: true,
        cargo_arguments: Vec::new(),
        qr: QrRequest::default(),
    };
    let mut forward = false;
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        if forward {
            options.cargo_arguments.push(arguments[index].clone());
        } else {
            match argument {
                "--" => {
                    options.cargo_arguments.push(argument.to_string());
                    forward = true;
                }
                "--no-watch" => options.watch = false,
                "--qr" => options.qr.enabled = true,
                "--qr-ascii" => {
                    options.qr.enabled = true;
                    options.qr.ascii = true;
                }
                "--qr-invert" => {
                    options.qr.enabled = true;
                    options.qr.inverted = Some(true);
                }
                "--ec" => {
                    index += 1;
                    let level = arguments.get(index).ok_or_else(|| {
                        input_error("`--ec` requires an error-correction level (L, M, Q, or H)")
                    })?;
                    options.qr.error_correction =
                        ErrorCorrection::parse_level(level).map_err(input_error)?;
                }
                option if option.starts_with("--ec=") => {
                    let level = &option["--ec=".len()..];
                    options.qr.error_correction =
                        ErrorCorrection::parse_level(level).map_err(input_error)?;
                }
                _ => options.cargo_arguments.push(arguments[index].clone()),
            }
        }
        index += 1;
    }
    Ok(options)
}

pub(super) fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let options = parse_arguments(arguments)?;
    let qr = options.qr;
    let cargo_arguments = options.cargo_arguments;
    if !options.watch {
        return run_once(&cargo_arguments, qr);
    }

    SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);
    ctrlc::set_handler(|| SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst))
        .map_err(|error| input_error(format!("failed to install Ctrl-C handler: {error}")))?;

    let mut signature = source_signature(&std::env::current_dir()?)?;
    loop {
        if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
            return Ok(());
        }
        println!("Starting application (watching Rust, TOML, SQL, Cargo.lock, and .env files)…");
        let mut child = spawn_cargo_run(&cargo_arguments, qr)?;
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

fn run_once(arguments: &[String], qr: QrRequest) -> Result<(), Box<dyn Error>> {
    if !qr.enabled {
        // Without `--qr` the application keeps the terminal exactly as it was,
        // process group included, so it still receives Ctrl-C directly.
        let status = cargo_run_command(arguments)?.status()?;
        return run_status(status);
    }
    let mut child = spawn_cargo_run(arguments, qr)?;
    let status = child.wait()?;
    run_status(status)
}

fn run_status(status: std::process::ExitStatus) -> Result<(), Box<dyn Error>> {
    if status.success() {
        Ok(())
    } else {
        Err(input_error(format!("`cargo run` exited with {status}")))
    }
}

/// Builds the `cargo run` invocation the CLI runs the application with.
///
/// It is the one place a spawned or inherited application is started, so the
/// `.env` file reaches both: the forwarded variables are part of the command,
/// not of a path.
fn cargo_run_command(arguments: &[String]) -> Result<Command, Box<dyn Error>> {
    let mut command = Command::new("cargo");
    command.arg("run").args(arguments);
    apply_dotenv(&mut command)?;
    Ok(command)
}

fn spawn_cargo_run(arguments: &[String], qr: QrRequest) -> Result<Child, Box<dyn Error>> {
    let mut command = cargo_run_command(arguments)?;
    command
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        // Without `--qr` the application keeps the terminal, so it still detects
        // colours and widths exactly as it would without the wrapper.
        .stdout(if qr.enabled {
            Stdio::piped()
        } else {
            Stdio::inherit()
        });
    configure_process_group(&mut command);
    let mut child = command.spawn()?;
    if qr.enabled {
        if let Some(stdout) = child.stdout.take() {
            forward_output(stdout, qr);
        }
    }
    Ok(child)
}

/// Reads the `.env` file of the working directory, in name order.
fn dotenv_variables(path: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    linda_core::dotenv::read_if_exists(path).map_err(|error| {
        input_error(format!(
            "invalid `.env` file `{}`: {error}",
            path.to_string_lossy()
        ))
    })
}

/// Everything a `.env` file provides except the names the CLI already exports.
///
/// Separating the decision from the process environment keeps the rule testable:
/// `LINDA_DATABASE_URL=... cargo linda run` wins over the file, so a committed
/// `.env` can hold a safe default and a shell can still override it.
fn forwardable_variables(
    variables: BTreeMap<String, String>,
    is_exported: impl Fn(&str) -> bool,
) -> Vec<(String, String)> {
    variables
        .into_iter()
        .filter(|(name, _)| !is_exported(name))
        .collect()
}

/// Adds the variables of `./.env` to the application the CLI is about to run.
fn apply_dotenv(command: &mut Command) -> Result<(), Box<dyn Error>> {
    let variables = dotenv_variables(Path::new(".env"))?;
    for (name, value) in forwardable_variables(variables, |name| std::env::var_os(name).is_some()) {
        command.env(name, value);
    }
    Ok(())
}

/// Copies the application output, adding a scannable code the first time it
/// announces where it listens.
fn forward_output(stdout: ChildStdout, qr: QrRequest) {
    thread::spawn(move || {
        let mut reader = io::BufReader::new(stdout);
        let mut buffer = Vec::new();
        let mut printed = false;
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&buffer);
            let text = text.trim_end_matches(['\n', '\r']);
            println!("{text}");
            let _ = io::stdout().flush();
            if !printed {
                if let Some(url) = logged_url(text) {
                    printed = true;
                    print_panel(&url, qr);
                }
            }
        }
    });
}

/// Address announced by a Linda application, as in
/// `petclinic listening on http://127.0.0.1:8080`.
pub(super) fn logged_url(line: &str) -> Option<String> {
    let marker = "listening on ";
    let start = line.find(marker)? + marker.len();
    let candidate = line[start..].split_whitespace().next()?;
    let candidate = candidate.trim_end_matches([',', '.', ';', ')', ']']);
    if candidate.starts_with("http://") || candidate.starts_with("https://") {
        Some(candidate.to_string())
    } else {
        None
    }
}

#[cfg(unix)]
pub(super) fn configure_process_group(command: &mut Command) {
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
pub(super) fn configure_process_group(_command: &mut Command) {}

pub(super) fn terminate_child_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        let process_group = match i32::try_from(child.id()) {
            Ok(value) => value,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        };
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

pub(super) fn source_signature(root: &Path) -> io::Result<u64> {
    let mut files = Vec::new();
    let entries = fs::read_dir(root)?;
    collect_source_entries(entries, &mut files)?;
    files.sort();
    source_signature_for_files(&files)
}

fn source_signature_for_files(files: &[PathBuf]) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    for path in files {
        let Some(metadata) = ignore_not_found(retry_sharing_violation(|| fs::metadata(path)))?
        else {
            continue;
        };
        let Some(contents) = ignore_not_found(retry_sharing_violation(|| fs::read(path)))? else {
            continue;
        };
        path.hash(&mut hasher);
        metadata.len().hash(&mut hasher);
        metadata
            .modified()?
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .hash(&mut hasher);
        contents.hash(&mut hasher);
    }
    Ok(hasher.finish())
}

/// Retries transient Windows 10 NTFS sharing violations (`ERROR_SHARING_VIOLATION`,
/// OS error 32) caused by IDE atomic saves or antivirus minifilter scans.
fn retry_sharing_violation<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const WINDOWS_SHARING_VIOLATION: i32 = 32;
    let mut attempts = 0_u8;
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(error)
                if attempts < 3 && error.raw_os_error() == Some(WINDOWS_SHARING_VIOLATION) =>
            {
                attempts += 1;
                thread::sleep(Duration::from_millis(15));
            }
            Err(error) => return Err(error),
        }
    }
}

fn collect_sources(directory: &Path, output: &mut Vec<PathBuf>) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    collect_source_entries(entries, output)
}

fn collect_source_entries(entries: fs::ReadDir, output: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in entries {
        let Some(entry) = ignore_not_found(entry)? else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name();
        if should_skip_directory(&name) {
            continue;
        }
        let Some(file_type) = ignore_not_found(entry.file_type())? else {
            continue;
        };
        if file_type.is_dir() {
            collect_sources(&path, output)?;
        } else if file_type.is_file() && is_watched_file(&path) {
            output.push(path);
        }
    }
    Ok(())
}

fn ignore_not_found<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn should_skip_directory(name: &OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(
            "target"
                | ".git"
                | ".idea"
                | ".vscode"
                | ".agents"
                | "node_modules"
                | "dist"
                | ".angular"
                | "coverage"
                | ".linda-tools"
        )
    )
}

fn is_watched_file(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(OsStr::to_str),
        // `.env` counts because the application reads it at startup: a change
        // there needs the same restart a configuration file does.
        Some("Cargo.toml" | "Cargo.lock" | ".env")
    ) || path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| matches!(extension, "rs" | "toml" | "sql"))
}

#[cfg(test)]
mod tests {
    use super::{
        collect_sources, dotenv_variables, forwardable_variables, retry_sharing_violation,
        source_signature, source_signature_for_files,
    };
    use std::{fs, io};
    use tempfile::tempdir;

    #[test]
    fn watches_sql_migrations_but_ignores_unrelated_markdown() {
        let root = tempdir().expect("temporary project directory");
        let migrations = root.path().join("migrations");
        fs::create_dir_all(&migrations).expect("create migrations directory");
        let migration = migrations.join("1_create_records.sql");
        let readme = root.path().join("README.md");
        fs::write(&migration, "CREATE TABLE records (id INTEGER PRIMARY KEY);")
            .expect("write migration");
        fs::write(&readme, "initial documentation").expect("write README");
        let initial_signature = source_signature(root.path()).expect("initial signature");

        fs::write(
            &migration,
            "CREATE TABLE records (id INTEGER PRIMARY KEY, label TEXT NOT NULL);",
        )
        .expect("update migration");
        let migration_signature = source_signature(root.path()).expect("migration signature");

        fs::write(&readme, "updated documentation").expect("update README");
        let documentation_signature =
            source_signature(root.path()).expect("documentation signature");

        assert_ne!(initial_signature, migration_signature);
        assert_eq!(migration_signature, documentation_signature);
    }

    #[test]
    fn ignores_directories_removed_after_discovery() {
        let root = tempdir().expect("temporary project directory");
        let removed_directory = root.path().join("removed");
        fs::create_dir_all(&removed_directory).expect("create source directory");
        fs::write(removed_directory.join("main.rs"), "fn main() {}\n").expect("write source");
        fs::remove_dir_all(&removed_directory).expect("remove source directory");

        let mut files = Vec::new();
        collect_sources(&removed_directory, &mut files).expect("ignore removed source directory");

        assert!(files.is_empty());
    }

    #[test]
    fn ignores_sources_removed_after_collection() {
        let root = tempdir().expect("temporary project directory");
        let stable_source = root.path().join("main.rs");
        let removed_source = root.path().join("removed.rs");
        fs::write(&stable_source, "fn main() {}\n").expect("write stable source");
        fs::write(&removed_source, "fn removed() {}\n").expect("write removable source");
        let discovered_files = vec![stable_source.clone(), removed_source.clone()];
        let remaining_files = vec![stable_source];
        fs::remove_file(removed_source).expect("remove source after discovery");

        assert_eq!(
            source_signature_for_files(&discovered_files).expect("signature after source removal"),
            source_signature_for_files(&remaining_files).expect("signature for remaining source")
        );
    }

    #[test]
    fn watches_the_dotenv_file_so_a_change_restarts_the_application() {
        let root = tempdir().expect("temporary project directory");
        let dotenv = root.path().join(".env");
        fs::write(&dotenv, "LINDA_LOGGING__LEVEL__ROOT=DEBUG\n").expect("write .env");
        // A file that only looks related must not be watched: the application
        // reads `.env` and nothing else.
        fs::write(root.path().join(".env.local"), "LINDA_SERVER_PORT=9000\n")
            .expect("write the near miss");

        let initial = source_signature(root.path()).expect("initial signature");
        fs::write(&dotenv, "LINDA_LOGGING__LEVEL__ROOT=WARN\n").expect("edit .env");
        let edited = source_signature(root.path()).expect("signature after the edit");
        assert_ne!(
            initial, edited,
            "editing `.env` restarts the application so it reads the new value"
        );

        let mut files = Vec::new();
        collect_sources(root.path(), &mut files).expect("collect sources");
        let names = files
            .iter()
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert!(names.contains(&".env".to_owned()));
        assert!(!names.contains(&".env.local".to_owned()));
    }

    #[test]
    fn forwards_the_dotenv_file_except_what_is_already_exported() {
        let root = tempdir().expect("temporary project directory");
        let dotenv = root.path().join(".env");
        fs::write(
            &dotenv,
            "# the application reads these\nLINDA_DATABASE__URL=postgres://file\nLOG_LEVEL=debug\n",
        )
        .expect("write .env");

        let variables = dotenv_variables(&dotenv).expect("read .env");
        assert_eq!(
            variables.iter().collect::<Vec<_>>(),
            vec![
                (
                    &"LINDA_DATABASE__URL".to_owned(),
                    &"postgres://file".to_owned()
                ),
                (&"LOG_LEVEL".to_owned(), &"debug".to_owned()),
            ],
            "the file is read in name order"
        );

        let forwarded = forwardable_variables(variables, |name| name == "LOG_LEVEL");
        assert_eq!(
            forwarded,
            vec![(
                "LINDA_DATABASE__URL".to_owned(),
                "postgres://file".to_owned()
            )],
            "an exported variable keeps the shell value"
        );
    }

    #[test]
    fn reports_a_dotenv_file_it_cannot_read() {
        let root = tempdir().expect("temporary project directory");
        let dotenv = root.path().join(".env");
        fs::write(&dotenv, "this line names nothing\n").expect("write .env");

        let error = dotenv_variables(&dotenv).expect_err("the line has no `=`");

        assert!(error.to_string().contains(".env"));
        assert!(error.to_string().contains("expected `NAME=value`"));
        // A missing file is not an error: a checkout without `.env` still runs.
        assert!(dotenv_variables(&root.path().join("absent.env"))
            .expect("absent file")
            .is_empty());
    }

    #[test]
    fn skips_agent_and_frontend_directories_and_retries_windows_sharing_violations() {
        let root = tempdir().expect("temporary project directory");
        fs::create_dir_all(root.path().join("src")).expect("create src");
        fs::create_dir_all(root.path().join(".agents/manuals")).expect("create .agents");
        fs::create_dir_all(root.path().join("node_modules/pkg")).expect("create node_modules");
        fs::write(root.path().join("src/main.rs"), "fn main() {}\n").expect("write main.rs");
        fs::write(root.path().join(".agents/manuals/guide.toml"), "x = 1\n")
            .expect("write ignored agent file");
        fs::write(root.path().join("node_modules/pkg/index.toml"), "x = 1\n")
            .expect("write ignored frontend file");

        let mut files = Vec::new();
        collect_sources(root.path(), &mut files).expect("collect source entries");
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("src/main.rs"));

        let mut calls = 0_u8;
        let recovered = retry_sharing_violation(|| {
            calls += 1;
            if calls < 3 {
                Err(io::Error::from_raw_os_error(32))
            } else {
                Ok("ok")
            }
        })
        .expect("sharing violation recovered on third attempt");
        assert_eq!(recovered, "ok");
        assert_eq!(calls, 3);
    }
}
