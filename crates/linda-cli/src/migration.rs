use crate::error::input_error;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn migrate_command(arguments: &[String]) -> Result<(), Box<dyn Error>> {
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

pub(super) fn sqlx_cli_spawn_error(error: io::Error) -> Box<dyn Error> {
    if error.kind() == io::ErrorKind::NotFound {
        input_error(concat!(
            "`sqlx` CLI is required for `cargo linda migrate run`; install it with `",
            "cargo install sqlx-cli --no-default-features --features sqlite,postgres,mysql`",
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

pub(super) fn create_migration_file(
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
