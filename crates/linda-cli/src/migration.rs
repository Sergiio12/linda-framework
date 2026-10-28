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
        [action, rest @ ..] if action == "status" => migration_status(rest),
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
            "use `cargo linda migrate add <name>`, `cargo linda migrate status`, or `cargo linda migrate run`",
        )),
    }
}

pub(super) fn migration_status(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--path" => {
                idx += 1;
                let dir = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(dir);
            }
            option => return Err(input_error(format!("unexpected option `{option}`"))),
        }
        idx += 1;
    }

    let entries = collect_migration_statuses(&root.join("migrations"))?;
    if entries.is_empty() {
        println!(
            "No SQL migrations found in {}",
            root.join("migrations").display()
        );
        return Ok(());
    }
    println!("{:<16} {:<18} FILENAME", "VERSION", "CHECKSUM(FNV1A)");
    for (version, checksum, filename) in entries {
        println!("{version:<16} {checksum:016x}   {filename}");
    }
    Ok(())
}

pub(super) type MigrationStatusRow = (u128, u64, String);

pub(super) fn collect_migration_statuses(
    migrations_dir: &Path,
) -> Result<Vec<MigrationStatusRow>, Box<dyn Error>> {
    if !migrations_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    let mut seen_versions = std::collections::BTreeMap::new();
    for entry in fs::read_dir(migrations_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(OsStr::to_str) != Some("sql") {
            continue;
        }
        let Some(filename) = path.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        let Some(stem) = filename.strip_suffix(".sql") else {
            continue;
        };
        let Some((ver_raw, desc)) = stem.split_once('_') else {
            return Err(input_error(format!(
                "invalid migration filename `{filename}` (expected `<version>_<description>.sql`)"
            )));
        };
        let version: u128 = ver_raw.parse().map_err(|_| {
            input_error(format!(
                "non-numeric migration version `{ver_raw}` in `{filename}`"
            ))
        })?;
        if version == 0 || desc.trim().is_empty() {
            return Err(input_error(format!(
                "migration `{filename}` must have positive version and non-empty description"
            )));
        }
        if let Some(prev) = seen_versions.insert(version, filename.to_owned()) {
            return Err(input_error(format!(
                "duplicate migration version `{version}` in `{prev}` and `{filename}`"
            )));
        }
        let sql = fs::read_to_string(&path)?;
        let checksum = fnv1a_normalized(&sql);
        rows.push((version, checksum, filename.to_owned()));
    }
    rows.sort_by_key(|row| row.0);
    Ok(rows)
}

fn fnv1a_normalized(sql: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let bytes = sql.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        let b = if bytes[idx] == b'\r' && bytes.get(idx + 1) == Some(&b'\n') {
            idx += 1;
            b'\n'
        } else {
            bytes[idx]
        };
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
        idx += 1;
    }
    hash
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
