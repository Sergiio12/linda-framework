//! Windows 10 Named Pipes (`\\.\pipe\<name>`) and Unix Domain Socket local IPC
//! addressing, Win32 device-name validation, and polyglot client generators
//! (C#/.NET `NamedPipeClientStream` and ASCII Windows PowerShell 5.1).

use std::fmt;
use std::path::{Path, PathBuf};

/// Maximum full Win32 Named Pipe path length (`\\.\pipe\<name>`, 256 chars on Windows 10).
pub const MAX_WIN32_NAMED_PIPE_CHARS: usize = 256;

const WIN32_PIPE_PREFIX: &str = r"\\.\pipe\";

const RESERVED_DOS_DEVICES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validation errors raised when constructing a [`LocalIpcEndpoint`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalIpcError {
    /// Pipe name is empty.
    EmptyName,
    /// Full `\\.\pipe\<name>` path exceeds Win32's 256-character ceiling.
    TooLong { len: usize, max: usize },
    /// Name contains `\`, `/`, `:`, whitespace, or control characters.
    InvalidCharacter(char),
    /// Name collides with a reserved Windows 10 DOS device (`CON`, `NUL`, `COM1`, …).
    ReservedWindowsDevice(String),
}

impl fmt::Display for LocalIpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "IPC pipe name must not be empty"),
            Self::TooLong { len, max } => {
                write!(
                    f,
                    "Windows Named Pipe path length {len} exceeds maximum {max}"
                )
            }
            Self::InvalidCharacter(ch) => {
                write!(f, "IPC pipe name contains disallowed character `{ch:?}`")
            }
            Self::ReservedWindowsDevice(name) => {
                write!(f, "`{name}` is a reserved Windows 10 device name")
            }
        }
    }
}

impl std::error::Error for LocalIpcError {}

/// Validated cross-platform local IPC endpoint pairing a Windows 10 Named Pipe
/// (`\\.\pipe\<name>`) with a POSIX Unix Domain Socket path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalIpcEndpoint {
    name: String,
    unix_dir: PathBuf,
}

impl LocalIpcEndpoint {
    /// Validates `name` against both Windows 10 Win32 Named Pipe rules and POSIX
    /// socket filename rules.
    pub fn new(name: impl Into<String>) -> Result<Self, LocalIpcError> {
        let name = name.into();
        if name.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        for ch in name.chars() {
            if !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '_' | '.') {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        let stem = name.split('.').next().unwrap_or(&name).to_ascii_uppercase();
        if RESERVED_DOS_DEVICES.contains(&stem.as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(name));
        }
        let win_len = WIN32_PIPE_PREFIX.len() + name.len();
        if win_len > MAX_WIN32_NAMED_PIPE_CHARS {
            return Err(LocalIpcError::TooLong {
                len: win_len,
                max: MAX_WIN32_NAMED_PIPE_CHARS,
            });
        }
        Ok(Self {
            name,
            unix_dir: PathBuf::from("/tmp"),
        })
    }

    /// Overrides the directory used for the POSIX `.sock` file on Linux / macOS.
    pub fn with_unix_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.unix_dir = dir.as_ref().to_path_buf();
        self
    }

    /// Validated logical pipe identifier (without `\\.\pipe\`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Canonical Windows 10 Named Pipe path (`\\.\pipe\<name>`).
    pub fn windows_named_pipe_path(&self) -> String {
        format!("{WIN32_PIPE_PREFIX}{}", self.name)
    }

    /// Canonical POSIX Unix Domain Socket path (`<unix_dir>/<name>.sock`).
    pub fn unix_socket_path(&self) -> PathBuf {
        self.unix_dir.join(format!("{}.sock", self.name))
    }

    /// Active OS native endpoint string (`\\.\pipe\<name>` on Windows, `.sock` on Unix).
    pub fn native_address(&self) -> String {
        #[cfg(windows)]
        {
            self.windows_named_pipe_path()
        }
        #[cfg(not(windows))]
        {
            self.unix_socket_path().to_string_lossy().into_owned()
        }
    }

    /// Generates an ASCII-clean Windows PowerShell 5.1 diagnostic client snippet
    /// connecting to `\\.\pipe\<name>` via `System.IO.Pipes.NamedPipeClientStream`.
    pub fn render_windows10_powershell_client(&self, timeout_ms: u32) -> String {
        format!(
            "$pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', '{}', [System.IO.Pipes.PipeDirection]::InOut)\n\
             try {{\n\
             \x20 $pipe.Connect({timeout_ms})\n\
             \x20 $writer = New-Object System.IO.StreamWriter($pipe)\n\
             \x20 $writer.AutoFlush = $true\n\
             \x20 $reader = New-Object System.IO.StreamReader($pipe)\n\
             \x20 $writer.WriteLine('{{\"op\":\"ping\"}}')\n\
             \x20 Write-Output $reader.ReadLine()\n\
             }} finally {{\n\
             \x20 $pipe.Dispose()\n\
             }}\n",
            self.name
        )
    }

    /// Generates a C# / .NET client helper snippet for Windows 10 desktop apps (WPF / WinForms / MAUI).
    pub fn render_csharp_client_snippet(&self, timeout_ms: u32) -> String {
        format!(
            "using var pipe = new System.IO.Pipes.NamedPipeClientStream(\".\", \"{}\", System.IO.Pipes.PipeDirection.InOut);\n\
             await pipe.ConnectAsync({timeout_ms}, cancellationToken);\n",
            self.name
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_win32_named_pipes_rejects_dos_devices_and_renders_ascii_ps1() {
        let ep = LocalIpcEndpoint::new("linda-orders-ipc").expect("valid pipe");
        assert_eq!(ep.windows_named_pipe_path(), r"\\.\pipe\linda-orders-ipc");
        assert_eq!(
            ep.unix_socket_path(),
            PathBuf::from("/tmp/linda-orders-ipc.sock")
        );

        let ps1 = ep.render_windows10_powershell_client(2_000);
        assert!(ps1.is_ascii());
        assert!(ps1.contains("NamedPipeClientStream('.', 'linda-orders-ipc'"));
        assert!(ep
            .render_csharp_client_snippet(2_000)
            .contains("ConnectAsync(2000"));

        // Reject reserved Windows 10 DOS device names and path separators
        assert!(matches!(
            LocalIpcEndpoint::new("CON"),
            Err(LocalIpcError::ReservedWindowsDevice(_))
        ));
        assert!(matches!(
            LocalIpcEndpoint::new("NUL.json"),
            Err(LocalIpcError::ReservedWindowsDevice(_))
        ));
        assert!(matches!(
            LocalIpcEndpoint::new(r"bad\slash"),
            Err(LocalIpcError::InvalidCharacter('\\'))
        ));
    }
}
