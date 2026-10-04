use crate::error::input_error;
use std::collections::hash_map::DefaultHasher;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

pub(super) fn run_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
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

pub(super) fn source_signature(root: &Path) -> io::Result<u64> {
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
