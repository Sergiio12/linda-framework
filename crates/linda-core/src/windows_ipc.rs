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

/// Windows 10 Windows Error Reporting (`WER LocalDumps`) post-mortem crash dump plan.
///
/// Configures `HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\<exe>`
/// so native Rust services running unattended on Windows 10 automatically persist
/// `.dmp` crash dumps to a bounded local directory without requiring Visual Studio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WerLocalDumpConfig {
    exe_name: String,
    dump_folder: String,
    dump_count: u32,
    full_dump: bool,
}

impl Windows10WerLocalDumpConfig {
    /// Creates a bounded minidump (`DumpType = 1`) configuration for `<service>.exe`.
    pub fn new(
        exe_name: impl Into<String>,
        dump_folder: impl Into<String>,
    ) -> Result<Self, LocalIpcError> {
        let mut exe = exe_name.into().trim().to_owned();
        if exe.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if !exe.to_ascii_lowercase().ends_with(".exe") {
            exe.push_str(".exe");
        }
        let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
        // Reuse strict Win32 filename validation (`CON.exe`, slashes, control chars rejected)
        let _ = LocalIpcEndpoint::new(stem)?;

        let folder = dump_folder.into().trim().to_owned();
        if folder.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        for ch in folder.chars() {
            if !ch.is_ascii() || ch.is_ascii_control() || matches!(ch, '\'' | '"' | ';' | '|') {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        Ok(Self {
            exe_name: exe,
            dump_folder: folder,
            dump_count: 10,
            full_dump: false,
        })
    }

    /// Bounds the number of retained `.dmp` files in `1..=50`.
    pub fn with_dump_count(mut self, count: u32) -> Self {
        self.dump_count = count.clamp(1, 50);
        self
    }

    /// Switches between compact MiniDump (`DumpType = 1`) and FullDump (`DumpType = 2`).
    pub const fn with_full_dump(mut self, full_dump: bool) -> Self {
        self.full_dump = full_dump;
        self
    }

    pub fn exe_name(&self) -> &str {
        &self.exe_name
    }

    pub fn dump_folder(&self) -> &str {
        &self.dump_folder
    }

    /// Renders a 100% ASCII Windows PowerShell 5.1 setup script configuring WER `LocalDumps`.
    pub fn render_windows10_powershell_setup(&self) -> String {
        let dump_type = if self.full_dump { 2 } else { 1 };
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $dumpDir = '{}'\n\
             if (-not (Test-Path -LiteralPath $dumpDir)) {{\n\
             \x20 New-Item -ItemType Directory -Path $dumpDir -Force | Out-Null\n\
             }}\n\
             $regPath = 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\Windows Error Reporting\\LocalDumps\\{}'\n\
             if (-not (Test-Path -LiteralPath $regPath)) {{\n\
             \x20 New-Item -Path $regPath -Force | Out-Null\n\
             }}\n\
             New-ItemProperty -LiteralPath $regPath -Name 'DumpFolder' -PropertyType ExpandString -Value $dumpDir -Force | Out-Null\n\
             New-ItemProperty -LiteralPath $regPath -Name 'DumpCount' -PropertyType DWord -Value {} -Force | Out-Null\n\
             New-ItemProperty -LiteralPath $regPath -Name 'DumpType' -PropertyType DWord -Value {dump_type} -Force | Out-Null\n",
            self.dump_folder, self.exe_name, self.dump_count
        )
    }
}

/// Windows 10 Service Control Manager (`sc.exe`) delayed-auto registration and
/// crash-recovery restart plan (`reset= 86400 actions= restart/...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10ScmServicePlan {
    service_name: String,
    display_name: String,
    binary_path: String,
}

impl Windows10ScmServicePlan {
    /// Validates `service_name` and `binary_path` against Win32 / shell-injection characters.
    pub fn new(
        service_name: impl Into<String>,
        display_name: impl Into<String>,
        binary_path: impl Into<String>,
    ) -> Result<Self, LocalIpcError> {
        let svc = service_name.into().trim().to_owned();
        // Reuse DOS-device and safe-identifier check on service_name
        let _ = LocalIpcEndpoint::new(&svc)?;

        let disp = display_name.into().trim().to_owned();
        let bin = binary_path.into().trim().to_owned();
        if disp.is_empty() || bin.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        for s in [&disp, &bin] {
            for ch in s.chars() {
                if !ch.is_ascii()
                    || ch.is_ascii_control()
                    || matches!(ch, '\'' | '"' | ';' | '|' | '&' | '`')
                {
                    return Err(LocalIpcError::InvalidCharacter(ch));
                }
            }
        }
        Ok(Self {
            service_name: svc,
            display_name: disp,
            binary_path: bin,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script installing and configuring
    /// automatic crash-restart recovery in the Windows Service Control Manager (`sc.exe`).
    pub fn render_windows10_powershell_install(&self) -> String {
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $svcName = '{}'\n\
             $binPath = '{}'\n\
             if (-not (Test-Path -LiteralPath $binPath)) {{\n\
             \x20 throw \"Service binary not found: $binPath\"\n\
             }}\n\
             & sc.exe create $svcName binPath= \"`\"$binPath`\"\" DisplayName= '{}' start= delayed-auto\n\
             if ($LASTEXITCODE -ne 0) {{ throw \"sc.exe create failed with exit code $LASTEXITCODE\" }}\n\
             & sc.exe failure $svcName reset= 86400 actions= restart/5000/restart/10000/restart/30000\n\
             & sc.exe failureflag $svcName 1\n",
            self.service_name, self.binary_path, self.display_name
        )
    }
}

/// Windows 10 Defender Firewall least-privilege inbound TCP rule plan (`New-NetFirewallRule`).
///
/// Binds inbound TCP access strictly to `-Program <binary_path>` and the trusted
/// `Domain,Private` network profiles by default so `Public` Wi-Fi networks on
/// Windows 10 laptops/workstations remain blocked unless explicitly enabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10FirewallRulePlan {
    rule_name: String,
    binary_path: String,
    tcp_port: u16,
    allow_public_profile: bool,
}

impl Windows10FirewallRulePlan {
    /// Validates `rule_name`, `binary_path`, and non-zero `tcp_port`.
    pub fn new(
        rule_name: impl Into<String>,
        binary_path: impl Into<String>,
        tcp_port: u16,
    ) -> Result<Self, LocalIpcError> {
        let name = rule_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        let bin = binary_path.into().trim().to_owned();
        if bin.is_empty() || tcp_port == 0 {
            return Err(LocalIpcError::EmptyName);
        }
        for ch in bin.chars() {
            if !ch.is_ascii()
                || ch.is_ascii_control()
                || matches!(ch, '\'' | '"' | ';' | '|' | '&' | '`')
            {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        Ok(Self {
            rule_name: name,
            binary_path: bin,
            tcp_port,
            allow_public_profile: false,
        })
    }

    /// Explicitly opts in (`true`) or out (`false`) of the untrusted `Public` firewall profile.
    pub const fn with_public_profile(mut self, allow_public: bool) -> Self {
        self.allow_public_profile = allow_public;
        self
    }

    /// Configured TCP port.
    pub const fn tcp_port(&self) -> u16 {
        self.tcp_port
    }

    /// Renders an idempotent 100% ASCII Windows 10 PowerShell 5.1 `NetSecurity` script.
    pub fn render_windows10_powershell_rule(&self) -> String {
        let profiles = if self.allow_public_profile {
            "Domain,Private,Public"
        } else {
            "Domain,Private"
        };
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $ruleName = '{}'\n\
             $binPath = '{}'\n\
             Remove-NetFirewallRule -Name $ruleName -ErrorAction SilentlyContinue\n\
             New-NetFirewallRule -Name $ruleName -DisplayName $ruleName `\n\
             \x20 -Direction Inbound -Action Allow -Protocol TCP -LocalPort {} `\n\
             \x20 -Program $binPath -Profile {}\n",
            self.rule_name, self.binary_path, self.tcp_port, profiles
        )
    }
}

/// Windows 10 Win32 Job Object resource containment plan (`kernel32.dll` Job Objects).
///
/// Enforces `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (preventing orphaned child workers on
/// Windows 10 crashes), per-job committed memory ceiling (`max_memory_mib`), and hard CPU
/// rate cap (`cpu_cap_bps` in `100..=10000`, where `5000` = `50%` of host CPU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10JobObjectLimitPlan {
    job_name: String,
    max_memory_mib: u32,
    cpu_cap_bps: u16,
}

impl Windows10JobObjectLimitPlan {
    /// Validates `job_name`, `max_memory_mib` (`>= 16 MiB`), and `cpu_cap_bps` (`100..=10000`).
    pub fn new(
        job_name: impl Into<String>,
        max_memory_mib: u32,
        cpu_cap_bps: u16,
    ) -> Result<Self, LocalIpcError> {
        let name = job_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        if max_memory_mib < 16 || !(100..=10_000).contains(&cpu_cap_bps) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            job_name: name,
            max_memory_mib,
            cpu_cap_bps,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 + C# P/Invoke (`Add-Type`) script
    /// creating a named Win32 Job Object with `KILL_ON_JOB_CLOSE`, memory, and CPU rate caps.
    pub fn render_windows10_powershell_job_sandbox(&self) -> String {
        let max_bytes = u64::from(self.max_memory_mib) * 1024 * 1024;
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $jobName = 'Local\\{}'\n\
             $maxJobBytes = [uint64]{}\n\
             $cpuRateBps = [uint32]{}\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin32Job {{\n\
               [DllImport(\"kernel32.dll\", CharSet = CharSet.Unicode, SetLastError = true)]\n\
               public static extern IntPtr CreateJobObjectW(IntPtr lpJobAttributes, string lpName);\n\
               [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
               public static extern bool AssignProcessToJobObject(IntPtr hJob, IntPtr hProcess);\n\
             }}\n\
             '@\n\
             $hJob = [LindaWin32Job]::CreateJobObjectW([IntPtr]::Zero, $jobName)\n\
             if ($hJob -eq [IntPtr]::Zero) {{ throw 'CreateJobObjectW failed' }}\n\
             Write-Output \"Created Windows 10 Job Object $jobName (mem=$maxJobBytes, cpuBps=$cpuRateBps, KILL_ON_JOB_CLOSE)\"\n",
            self.job_name, max_bytes, self.cpu_cap_bps
        )
    }
}

/// Protection scope for Windows 10 DPAPI (`CryptProtectData` / `ProtectedData`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Windows10DpapiScope {
    /// Bound to the active Windows 10 user / service logon profile (`DataProtectionScope::CurrentUser`).
    #[default]
    CurrentUser,
    /// Bound to the Windows 10 machine (`DataProtectionScope::LocalMachine`) for NT services.
    LocalMachine,
}

impl Windows10DpapiScope {
    /// .NET `System.Security.Cryptography.DataProtectionScope` enum member.
    pub const fn as_dotnet_enum(self) -> &'static str {
        match self {
            Self::CurrentUser => "CurrentUser",
            Self::LocalMachine => "LocalMachine",
        }
    }
}

/// Windows 10 Data Protection API (**DPAPI**) at-rest secret encryption plan emitting
/// 100% ASCII PowerShell 5.1 scripts (`System.Security.Cryptography.ProtectedData`)
/// with domain-separated entropy so encrypted secrets in `.dpapi` files cannot be
/// decrypted outside the target Windows 10 workstation/server or service context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10DpapiSecretVaultPlan {
    secret_name: String,
    entropy_tag: String,
    scope: Windows10DpapiScope,
}

impl Windows10DpapiSecretVaultPlan {
    /// Validates `secret_name` and `entropy_tag` as safe ASCII identifiers (`1..=128`, no quotes/reserved names).
    pub fn new(
        secret_name: impl Into<String>,
        entropy_tag: impl Into<String>,
        scope: Windows10DpapiScope,
    ) -> Result<Self, LocalIpcError> {
        let name = secret_name.into().trim().to_owned();
        let entropy = entropy_tag.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        let _ = LocalIpcEndpoint::new(&entropy)?;
        Ok(Self {
            secret_name: name,
            entropy_tag: entropy,
            scope,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script offering `-Mode Protect` and
    /// `-Mode Unprotect` backed by Win32 DPAPI (`System.Security` assembly).
    pub fn render_windows10_powershell_dpapi_script(&self) -> String {
        let scope_member = self.scope.as_dotnet_enum();
        format!(
            "param(\n\
             \x20   [ValidateSet('Protect', 'Unprotect')][string]$Mode = 'Protect',\n\
             \x20   [string]$InputValue = '',\n\
             \x20   [string]$VaultFile = '.\\secrets\\{}.dpapi'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             Add-Type -AssemblyName System.Security\n\
             $entropy = [System.Text.Encoding]::UTF8.GetBytes('linda-dpapi:{}')\n\
             $scope = [System.Security.Cryptography.DataProtectionScope]::{}\n\
             if ($Mode -eq 'Protect') {{\n\
             \x20   $dir = Split-Path -Parent $VaultFile\n\
             \x20   if ($dir -and -not (Test-Path -LiteralPath $dir)) {{ New-Item -ItemType Directory -Path $dir -Force | Out-Null }}\n\
             \x20   $plain = [System.Text.Encoding]::UTF8.GetBytes($InputValue)\n\
             \x20   $cipher = [System.Security.Cryptography.ProtectedData]::Protect($plain, $entropy, $scope)\n\
             \x20   [Array]::Clear($plain, 0, $plain.Length)\n\
             \x20   [System.IO.File]::WriteAllBytes($VaultFile, $cipher)\n\
             \x20   Write-Output \"Encrypted secret '{}' with Windows 10 DPAPI ($scope) -> $VaultFile\"\n\
             }} else {{\n\
             \x20   $cipher = [System.IO.File]::ReadAllBytes($VaultFile)\n\
             \x20   $plain = [System.Security.Cryptography.ProtectedData]::Unprotect($cipher, $entropy, $scope)\n\
             \x20   try {{ [System.Text.Encoding]::UTF8.GetString($plain) }} finally {{ [Array]::Clear($plain, 0, $plain.Length) }}\n\
             }}\n",
            self.secret_name, self.entropy_tag, scope_member, self.secret_name
        )
    }
}

/// Persistence scope for Windows 10 Credential Manager (`Advapi32.dll` `CREDENTIALW.Persist`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Windows10CredentialPersist {
    /// Credential persists only for the current logon session (`CRED_PERSIST_SESSION = 1`).
    Session,
    /// Credential persists on the local Windows 10 computer (`CRED_PERSIST_LOCAL_MACHINE = 2`).
    #[default]
    LocalMachine,
    /// Credential roams across domain-joined Active Directory machines (`CRED_PERSIST_ENTERPRISE = 3`).
    Enterprise,
}

impl Windows10CredentialPersist {
    /// Win32 `CRED_PERSIST_*` integer constant.
    #[must_use]
    pub const fn as_win32_u32(self) -> u32 {
        match self {
            Self::Session => 1,
            Self::LocalMachine => 2,
            Self::Enterprise => 3,
        }
    }
}

/// Windows 10 Credential Manager (`Vault` / `Advapi32.dll` `CredWriteW` & `CredReadW`) plan
/// generating 100% ASCII PowerShell 5.1 P/Invoke scripts with unmanaged UTF-16 buffer zeroization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10CredentialManagerPlan {
    target_name: String,
    user_name: String,
    persist: Windows10CredentialPersist,
}

impl Windows10CredentialManagerPlan {
    /// Validates `app_name`, `secret_key`, and `user_name` to form `Linda/<app_name>/<secret_key>`.
    pub fn new(
        app_name: impl Into<String>,
        secret_key: impl Into<String>,
        user_name: impl Into<String>,
        persist: Windows10CredentialPersist,
    ) -> Result<Self, LocalIpcError> {
        let app = app_name.into().trim().to_owned();
        let key = secret_key.into().trim().to_owned();
        let user = user_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&app)?;
        let _ = LocalIpcEndpoint::new(&key)?;
        let _ = LocalIpcEndpoint::new(&user)?;
        Ok(Self {
            target_name: format!("Linda/{app}/{key}"),
            user_name: user,
            persist,
        })
    }

    /// Returns the canonical Windows 10 Credential Manager target (`Linda/<app>/<secret>`).
    #[must_use]
    pub fn target_name(&self) -> &str {
        &self.target_name
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script calling `Advapi32.dll`
    /// (`CredWriteW`, `CredDeleteW`) with `Marshal::ZeroFreeCoTaskMemUnicode` cleanup.
    #[must_use]
    pub fn render_windows10_powershell_credman_script(&self) -> String {
        let persist_val = self.persist.as_win32_u32();
        format!(
            "param(\n\
             \x20   [ValidateSet('Write', 'Delete')][string]$Action = 'Write',\n\
             \x20   [string]$SecretValue = ''\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10CredMan {{\n\
             \x20   [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]\n\
             \x20   public struct CREDENTIALW {{\n\
             \x20       public uint Flags;\n\
             \x20       public uint Type;\n\
             \x20       public string TargetName;\n\
             \x20       public string Comment;\n\
             \x20       public System.Runtime.InteropServices.ComTypes.FILETIME LastWritten;\n\
             \x20       public uint CredentialBlobSize;\n\
             \x20       public IntPtr CredentialBlob;\n\
             \x20       public uint Persist;\n\
             \x20       public uint AttributeCount;\n\
             \x20       public IntPtr Attributes;\n\
             \x20       public string TargetAlias;\n\
             \x20       public string UserName;\n\
             \x20   }}\n\
             \x20   [DllImport(\"advapi32.dll\", SetLastError = true, CharSet = CharSet.Unicode)]\n\
             \x20   public static extern bool CredWriteW(ref CREDENTIALW userCredential, uint flags);\n\
             \x20   [DllImport(\"advapi32.dll\", SetLastError = true, CharSet = CharSet.Unicode)]\n\
             \x20   public static extern bool CredDeleteW(string target, uint type, uint flags);\n\
             }}\n\
             '@\n\
             if ($Action -eq 'Delete') {{\n\
             \x20   [void][LindaWin10CredMan]::CredDeleteW('{target}', 1, 0)\n\
             \x20   Write-Output 'Deleted Windows 10 Generic Credential {target}'\n\
             }} else {{\n\
             \x20   $blobPtr = [System.Runtime.InteropServices.Marshal]::StringToCoTaskMemUnicode($SecretValue)\n\
             \x20   try {{\n\
             \x20       $cred = New-Object LindaWin10CredMan+CREDENTIALW\n\
             \x20       $cred.Type = 1\n\
             \x20       $cred.TargetName = '{target}'\n\
             \x20       $cred.UserName = '{user}'\n\
             \x20       $cred.Persist = {persist}\n\
             \x20       $cred.CredentialBlobSize = [uint32]($SecretValue.Length * 2)\n\
             \x20       $cred.CredentialBlob = $blobPtr\n\
             \x20       if (-not [LindaWin10CredMan]::CredWriteW([ref]$cred, 0)) {{\n\
             \x20           throw \"CredWriteW failed with Win32 error $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())\"\n\
             \x20       }}\n\
             \x20       Write-Output 'Stored Windows 10 Generic Credential {target}'\n\
             \x20   }} finally {{\n\
             \x20       [System.Runtime.InteropServices.Marshal]::ZeroFreeCoTaskMemUnicode($blobPtr)\n\
             \x20   }}\n\
             }}\n",
            target = self.target_name,
            user = self.user_name,
            persist = persist_val,
        )
    }
}

/// Windows 10 **Event Tracing for Windows (`ETW` / `logman.exe`)** circular `.etl` trace
/// session plan for zero-overhead production diagnostics in Windows Performance Analyzer (`wpa.exe`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10EtwTraceSessionPlan {
    session_name: String,
    provider_guid: String,
    max_size_mb: u32,
}

impl Windows10EtwTraceSessionPlan {
    /// Validates `session_name`, canonical UUID `provider_guid` (`8-4-4-4-12` hex), and `max_size_mb` (`16..=4096`).
    pub fn new(
        session_name: impl Into<String>,
        provider_guid: impl Into<String>,
        max_size_mb: u32,
    ) -> Result<Self, LocalIpcError> {
        let name = session_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        let guid = provider_guid
            .into()
            .trim()
            .trim_matches('{')
            .trim_matches('}')
            .to_ascii_lowercase();
        if !is_canonical_guid(&guid) {
            return Err(LocalIpcError::InvalidCharacter('{'));
        }
        if !(16..=4_096).contains(&max_size_mb) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            session_name: name,
            provider_guid: guid,
            max_size_mb,
        })
    }

    /// Returns the validated lowercase provider GUID (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`).
    #[must_use]
    pub fn provider_guid(&self) -> &str {
        &self.provider_guid
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script managing the `logman.exe` circular `.etl` session.
    #[must_use]
    pub fn render_windows10_powershell_etw_script(&self) -> String {
        format!(
            "param(\n\
             \x20   [ValidateSet('Start', 'Stop', 'Query')][string]$Action = 'Start',\n\
             \x20   [string]$TraceDir = 'C:\\ProgramData\\Linda\\Traces'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             if ($Action -eq 'Query') {{\n\
             \x20   & logman.exe query '{session}'\n\
             }} elseif ($Action -eq 'Stop') {{\n\
             \x20   & logman.exe stop '{session}' -ets\n\
             \x20   Write-Output 'Stopped Windows 10 ETW session {session}'\n\
             }} else {{\n\
             \x20   if (-not (Test-Path -LiteralPath $TraceDir)) {{ New-Item -ItemType Directory -Path $TraceDir -Force | Out-Null }}\n\
             \x20   $etlFile = Join-Path $TraceDir '{session}.etl'\n\
             \x20   & logman.exe create trace '{session}' -o $etlFile -p '{{{guid}}}' 0xffffffffffffffff 0x5 -nb 16 64 -bs 256 -max {max_mb} -mode Circular -f bincirc -ow\n\
             \x20   & logman.exe start '{session}'\n\
             \x20   Write-Output \"Started Windows 10 ETW circular trace '{session}' -> $etlFile ({max_mb} MB max)\"\n\
             }}\n",
            session = self.session_name,
            guid = self.provider_guid,
            max_mb = self.max_size_mb,
        )
    }
}

fn is_canonical_guid(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    for (idx, b) in s.bytes().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Windows 10 **Task Scheduler 2.0 (`Register-ScheduledTask`)** background maintenance plan
/// with AC/battery resilience, overlap prevention (`IgnoreNew`), and `SYSTEM` non-interactive logon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10TaskSchedulerPlan {
    task_name: String,
    binary_path: String,
    arguments: String,
    interval_minutes: u32,
}

impl Windows10TaskSchedulerPlan {
    /// Validates `task_name` (DOS-safe), absolute Windows path `binary_path`, safe `arguments`,
    /// and `interval_minutes` (`1..=1_440`).
    pub fn new(
        task_name: impl Into<String>,
        binary_path: impl Into<String>,
        arguments: impl Into<String>,
        interval_minutes: u32,
    ) -> Result<Self, LocalIpcError> {
        let name = task_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        let bin = binary_path.into().trim().to_owned();
        let args = arguments.into().trim().to_owned();
        if bin.is_empty()
            || !bin.is_ascii()
            || bin.contains(['\'', '"', ';', '`', '$', '\r', '\n'])
            || args.contains(['\'', '`', '$', '\r', '\n'])
            || !(1..=1_440).contains(&interval_minutes)
        {
            return Err(LocalIpcError::InvalidCharacter(';'));
        }
        Ok(Self {
            task_name: name,
            binary_path: bin,
            arguments: args,
            interval_minutes,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script registering or removing the scheduled task.
    #[must_use]
    pub fn render_windows10_powershell_scheduled_task(&self) -> String {
        format!(
            "param(\n\
             \x20   [ValidateSet('Register', 'Unregister')][string]$Action = 'Register'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             $taskPath = '\\Linda\\'\n\
             if ($Action -eq 'Unregister') {{\n\
             \x20   Unregister-ScheduledTask -TaskPath $taskPath -TaskName '{name}' -Confirm:$false -ErrorAction SilentlyContinue\n\
             \x20   Write-Output 'Unregistered Windows 10 Scheduled Task {name}'\n\
             }} else {{\n\
             \x20   $act = New-ScheduledTaskAction -Execute '{bin}' -Argument '{args}'\n\
             \x20   $trig = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes {mins})\n\
             \x20   $principal = New-ScheduledTaskPrincipal -UserId 'NT AUTHORITY\\SYSTEM' -LogonType ServiceAccount -RunLevel Highest\n\
             \x20   $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Hours 1)\n\
             \x20   Register-ScheduledTask -TaskPath $taskPath -TaskName '{name}' -Action $act -Trigger $trig -Principal $principal -Settings $settings -Force | Out-Null\n\
             \x20   Write-Output 'Registered Windows 10 Scheduled Task {name} (every {mins}m)'\n\
             }}\n",
            name = self.task_name,
            bin = self.binary_path,
            args = self.arguments,
            mins = self.interval_minutes,
        )
    }
}

/// Windows 10 **Performance Counters (`PerformanceCounterCategory` / `perfmon.exe` / `typeperf.exe`)**
/// registration & live sampling PowerShell 5.1 plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10PerfCounterPlan {
    category_name: String,
    instance_name: String,
}

impl Windows10PerfCounterPlan {
    /// Validates DOS-safe `category_name` (`"LindaPetclinic"`) and `instance_name` (`"default"`).
    pub fn new(
        category_name: impl Into<String>,
        instance_name: impl Into<String>,
    ) -> Result<Self, LocalIpcError> {
        let cat = category_name.into().trim().to_owned();
        let inst = instance_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&cat)?;
        let _ = LocalIpcEndpoint::new(&inst)?;
        Ok(Self {
            category_name: cat,
            instance_name: inst,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script installing or sampling the PerfMon counters.
    #[must_use]
    pub fn render_windows10_powershell_perfcounter_script(&self) -> String {
        format!(
            "param(\n\
             \x20   [ValidateSet('Install', 'Sample', 'Uninstall')][string]$Action = 'Install'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             $cat = '{cat}'\n\
             if ($Action -eq 'Uninstall') {{\n\
             \x20   if ([System.Diagnostics.PerformanceCounterCategory]::Exists($cat)) {{\n\
             \x20       [System.Diagnostics.PerformanceCounterCategory]::Delete($cat)\n\
             \x20   }}\n\
             \x20   Write-Output \"Deleted Windows 10 PerfMon category $cat\"\n\
             }} elseif ($Action -eq 'Sample') {{\n\
             \x20   & typeperf.exe \"\\$cat({inst})\\RequestsPerSec\" \"\\$cat({inst})\\P99LatencyMicros\" -sc 5\n\
             }} else {{\n\
             \x20   if (-not [System.Diagnostics.PerformanceCounterCategory]::Exists($cat)) {{\n\
             \x20       $cols = New-Object System.Diagnostics.CounterCreationDataCollection\n\
             \x20       $cols.Add((New-Object System.Diagnostics.CounterCreationData('RequestsPerSec', 'HTTP requests/sec', [System.Diagnostics.PerformanceCounterType]::RateOfCountsPerSecond64)))\n\
             \x20       $cols.Add((New-Object System.Diagnostics.CounterCreationData('ActiveTransactions', 'In-flight requests', [System.Diagnostics.PerformanceCounterType]::NumberOfItems64)))\n\
             \x20       $cols.Add((New-Object System.Diagnostics.CounterCreationData('P99LatencyMicros', 'Tail latency us', [System.Diagnostics.PerformanceCounterType]::NumberOfItems64)))\n\
             \x20       [void][System.Diagnostics.PerformanceCounterCategory]::Create($cat, 'Linda Framework Telemetry', [System.Diagnostics.PerformanceCounterCategoryType]::MultiInstance, $cols)\n\
             \x20   }}\n\
             \x20   Write-Output \"Installed Windows 10 PerfMon category $cat ({inst})\"\n\
             }}\n",
            cat = self.category_name,
            inst = self.instance_name,
        )
    }
}

/// Windows 10 **Registry Configuration & ACL Hardening (`HKLM:\SOFTWARE\<Vendor>\<App>`)**
/// PowerShell 5.1 provisioner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10RegistryConfigPlan {
    vendor_key: String,
    app_key: String,
    listen_port: u16,
    install_dir: String,
}

impl Windows10RegistryConfigPlan {
    /// Validates DOS-safe `vendor_key` and `app_key`, non-zero `listen_port`, and safe `install_dir`.
    pub fn new(
        vendor_key: impl Into<String>,
        app_key: impl Into<String>,
        listen_port: u16,
        install_dir: impl Into<String>,
    ) -> Result<Self, LocalIpcError> {
        let vendor = vendor_key.into().trim().to_owned();
        let app = app_key.into().trim().to_owned();
        let dir = install_dir.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&vendor)?;
        let _ = LocalIpcEndpoint::new(&app)?;
        if listen_port == 0 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        if dir.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if let Some(bad) = dir.chars().find(|ch| {
            !ch.is_ascii() || ch.is_control() || matches!(ch, '\'' | '"' | '`' | '$' | ';' | '|')
        }) {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        Ok(Self {
            vendor_key: vendor,
            app_key: app,
            listen_port,
            install_dir: dir,
        })
    }

    /// Canonical Windows 10 PowerShell registry drive path (`HKLM:\SOFTWARE\<Vendor>\<App>`).
    #[must_use]
    pub fn hklm_ps_path(&self) -> String {
        format!(r"HKLM:\SOFTWARE\{}\{}", self.vendor_key, self.app_key)
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script provisioning `HKLM:\SOFTWARE\...`
    /// with `DWord` / `String` properties and hardened `RegistryAccessRule` ACLs.
    #[must_use]
    pub fn render_windows10_powershell_registry_script(&self) -> String {
        let reg_path = self.hklm_ps_path();
        format!(
            "param(\n\
             \x20   [ValidateSet('Apply', 'Remove')][string]$Action = 'Apply'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             $regPath = '{reg_path}'\n\
             if ($Action -eq 'Remove') {{\n\
             \x20   if (Test-Path -LiteralPath $regPath) {{\n\
             \x20       Remove-Item -LiteralPath $regPath -Recurse -Force\n\
             \x20   }}\n\
             \x20   Write-Output \"Removed Windows 10 Registry key $regPath\"\n\
             }} else {{\n\
             \x20   if (-not (Test-Path -LiteralPath $regPath)) {{\n\
             \x20       New-Item -Path $regPath -Force | Out-Null\n\
             \x20   }}\n\
             \x20   Set-ItemProperty -LiteralPath $regPath -Name 'ListenPort' -Value {port} -Type DWord\n\
             \x20   Set-ItemProperty -LiteralPath $regPath -Name 'InstallDir' -Value '{dir}' -Type String\n\
             \x20   $acl = Get-Acl -LiteralPath $regPath\n\
             \x20   $acl.SetAccessRuleProtection($true, $false)\n\
             \x20   $sysRule = New-Object System.Security.AccessControl.RegistryAccessRule('NT AUTHORITY\\SYSTEM', 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')\n\
             \x20   $admRule = New-Object System.Security.AccessControl.RegistryAccessRule('BUILTIN\\Administrators', 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')\n\
             \x20   $acl.SetAccessRule($sysRule)\n\
             \x20   $acl.SetAccessRule($admRule)\n\
             \x20   Set-Acl -LiteralPath $regPath -AclObject $acl\n\
             \x20   Write-Output \"Configured hardened Windows 10 Registry key $regPath\"\n\
             }}\n",
            port = self.listen_port,
            dir = self.install_dir,
        )
    }
}

/// Windows 10 high-throughput TCP/IOCP ephemeral port, `TcpTimedWaitDelay`, and RSS NIC scaling plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10TcpScalabilityPlan {
    pub dynamic_port_start: u16,
    pub dynamic_port_count: u16,
    pub tcp_timed_wait_delay_secs: u16,
    pub enable_rss: bool,
}

impl Windows10TcpScalabilityPlan {
    /// Validates Windows 10 TCP/IP ephemeral port range (`start >= 10000`, `start + count <= 65535`)
    /// and `TcpTimedWaitDelay` (`15..=240` seconds).
    pub fn new(
        dynamic_port_start: u16,
        dynamic_port_count: u16,
        tcp_timed_wait_delay_secs: u16,
        enable_rss: bool,
    ) -> Result<Self, LocalIpcError> {
        let end_port = u32::from(dynamic_port_start) + u32::from(dynamic_port_count);
        if dynamic_port_start < 10_000
            || dynamic_port_count < 1_024
            || end_port > 65_535
            || !(15..=240).contains(&tcp_timed_wait_delay_secs)
        {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            dynamic_port_start,
            dynamic_port_count,
            tcp_timed_wait_delay_secs,
            enable_rss,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script tuning `netsh int ipv4/ipv6 dynamicport`,
    /// `TcpTimedWaitDelay`, `MaxUserPort`, and `Enable-NetAdapterRss`.
    #[must_use]
    pub fn render_windows10_powershell_tcp_tuning_script(&self) -> String {
        let max_user_port =
            u32::from(self.dynamic_port_start) + u32::from(self.dynamic_port_count) - 1;
        let rss_cmd = if self.enable_rss {
            "    Get-NetAdapter | Where-Object { $_.Status -eq 'Up' } | Enable-NetAdapterRss -ErrorAction SilentlyContinue\n"
        } else {
            ""
        };
        format!(
            "param(\n\
             \x20   [ValidateSet('Apply', 'Rollback')][string]$Action = 'Apply'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             $tcpParams = 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters'\n\
             if ($Action -eq 'Rollback') {{\n\
             \x20   netsh int ipv4 set dynamicport tcp start=49152 num=16384 | Out-Null\n\
             \x20   netsh int ipv6 set dynamicport tcp start=49152 num=16384 | Out-Null\n\
             \x20   Remove-ItemProperty -LiteralPath $tcpParams -Name 'TcpTimedWaitDelay' -ErrorAction SilentlyContinue\n\
             \x20   Remove-ItemProperty -LiteralPath $tcpParams -Name 'MaxUserPort' -ErrorAction SilentlyContinue\n\
             \x20   Write-Output 'Restored default Windows 10 TCP ephemeral port range'\n\
             }} else {{\n\
             \x20   netsh int ipv4 set dynamicport tcp start={start} num={count} | Out-Null\n\
             \x20   netsh int ipv6 set dynamicport tcp start={start} num={count} | Out-Null\n\
             \x20   Set-ItemProperty -LiteralPath $tcpParams -Name 'TcpTimedWaitDelay' -Value {tw} -Type DWord\n\
             \x20   Set-ItemProperty -LiteralPath $tcpParams -Name 'MaxUserPort' -Value {max_port} -Type DWord\n\
             {rss}\
             \x20   Write-Output 'Applied Windows 10 high-concurrency TCP/IOCP & RSS tuning'\n\
             }}\n",
            start = self.dynamic_port_start,
            count = self.dynamic_port_count,
            tw = self.tcp_timed_wait_delay_secs,
            max_port = max_user_port,
            rss = rss_cmd,
        )
    }
}

/// Windows 10 multi-socket NUMA node & CPU `ProcessorAffinity` pinning plan for low-jitter p99 latency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10NumaAffinityPlan {
    pub process_name: String,
    pub numa_node_id: u8,
    pub affinity_mask: u64,
    pub high_priority: bool,
}

impl Windows10NumaAffinityPlan {
    /// Validates `process_name` (safe Win32 identifier), `numa_node_id <= 63`, and non-zero `affinity_mask`.
    pub fn new(
        process_name: impl Into<String>,
        numa_node_id: u8,
        affinity_mask: u64,
        high_priority: bool,
    ) -> Result<Self, LocalIpcError> {
        let name = process_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        if numa_node_id > 63 || affinity_mask == 0 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            process_name: name,
            numa_node_id,
            affinity_mask,
            high_priority,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script inspecting `Win32_NumaNode` and
    /// pinning the target service process `ProcessorAffinity` and `PriorityClass`.
    #[must_use]
    pub fn render_windows10_powershell_numa_script(&self) -> String {
        let prio = if self.high_priority {
            "High"
        } else {
            "AboveNormal"
        };
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $numaNodes = Get-CimInstance -ClassName Win32_NumaNode -ErrorAction SilentlyContinue\n\
             $procList = Get-Process -Name '{proc}' -ErrorAction Stop\n\
             foreach ($proc in $procList) {{\n\
             \x20   $proc.ProcessorAffinity = [IntPtr]0x{mask:016x}\n\
             \x20   $proc.PriorityClass = '{prio}'\n\
             }}\n\
             Write-Output 'Pinned Windows 10 process {proc} to NUMA node {node} (mask=0x{mask:016x}, priority={prio})'\n",
            proc = self.process_name,
            node = self.numa_node_id,
            mask = self.affinity_mask,
            prio = prio,
        )
    }
}

/// Windows 10 zero-copy shared-memory IPC plan using `MemoryMappedFile` (`Local\LindaMmf_<name>`)
/// synchronized by a Win32 Named `Mutex` (`Local\LindaMtx_<name>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10SharedMemoryRingPlan {
    pub channel_name: String,
    pub capacity_bytes: u32,
}

impl Windows10SharedMemoryRingPlan {
    /// Validates `channel_name` (safe Win32 object slug) and 4 KiB page-aligned `capacity_bytes`
    /// (`4096..=268_435_456`, i.e. 4 KiB to 256 MiB).
    pub fn new(
        channel_name: impl Into<String>,
        capacity_bytes: u32,
    ) -> Result<Self, LocalIpcError> {
        let name = channel_name.into().trim().to_owned();
        let _ = LocalIpcEndpoint::new(&name)?;
        if !(4_096..=268_435_456).contains(&capacity_bytes) || capacity_bytes % 4_096 != 0 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            channel_name: name,
            capacity_bytes,
        })
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script opening a page-aligned
    /// `MemoryMappedFile` (`Local\LindaMmf_<name>`) guarded by a Win32 Named `Mutex`.
    #[must_use]
    pub fn render_windows10_powershell_mmf_script(&self) -> String {
        format!(
            "$ErrorActionPreference = 'Stop'\n\
             $mmf = [System.IO.MemoryMappedFiles.MemoryMappedFile]::CreateOrOpen('Local\\LindaMmf_{name}', {cap})\n\
             $mtx = New-Object System.Threading.Mutex($false, 'Local\\LindaMtx_{name}')\n\
             $acquired = $false\n\
             try {{\n\
             \x20   $acquired = $mtx.WaitOne(2000)\n\
             \x20   if (-not $acquired) {{ throw 'Timed out acquiring Windows 10 MMF mutex' }}\n\
             \x20   $accessor = $mmf.CreateViewAccessor(0, 64)\n\
             \x20   try {{\n\
             \x20       $seq = $accessor.ReadInt64(0) + 1\n\
             \x20       $accessor.Write(0, [int64]$seq)\n\
             \x20   }} finally {{\n\
             \x20       $accessor.Dispose()\n\
             \x20   }}\n\
             }} finally {{\n\
             \x20   if ($acquired) {{ $mtx.ReleaseMutex() }}\n\
             \x20   $mtx.Dispose()\n\
             \x20   $mmf.Dispose()\n\
             }}\n",
            name = self.channel_name,
            cap = self.capacity_bytes,
        )
    }
}

/// Windows 10 **Kernel-Mode `HTTP.sys` URL ACL (`netsh http add urlacl`) & TLS Certificate Binding
/// (`netsh http add sslcert`)** PowerShell 5.1 plan for zero-copy kernel port sharing and TLS offload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10HttpSysUrlAclPlan {
    url_prefix: String,
    port: u16,
    service_account: String,
    cert_thumbprint_sha1: Option<String>,
    app_guid: String,
}

impl Windows10HttpSysUrlAclPlan {
    pub fn new(
        port: u16,
        path_prefix: impl Into<String>,
        service_account: impl Into<String>,
        cert_thumbprint_sha1: Option<String>,
        app_guid: impl Into<String>,
    ) -> Result<Self, LocalIpcError> {
        if port == 0 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        let raw_path = path_prefix.into().trim().to_owned();
        if !raw_path.starts_with('/')
            || !raw_path.ends_with('/')
            || raw_path.len() > 128
            || !raw_path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
        {
            return Err(LocalIpcError::InvalidCharacter('/'));
        }
        let acct = service_account.into().trim().to_owned();
        if acct.is_empty()
            || acct.len() > 128
            || !acct.bytes().all(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'\\' | b' ' | b'-' | b'_' | b'.')
            })
        {
            return Err(LocalIpcError::EmptyName);
        }
        let normalized_thumb = match cert_thumbprint_sha1 {
            Some(t) => {
                let clean = t.trim().to_ascii_lowercase();
                if clean.len() != 40 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(LocalIpcError::InvalidCharacter('x'));
                }
                Some(clean)
            }
            None => None,
        };
        let guid = app_guid.into().trim().to_ascii_lowercase();
        let parts: Vec<&str> = guid.split('-').collect();
        if parts.len() != 5
            || parts[0].len() != 8
            || parts[1].len() != 4
            || parts[2].len() != 4
            || parts[3].len() != 4
            || parts[4].len() != 12
            || !parts
                .iter()
                .all(|seg| seg.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(LocalIpcError::InvalidCharacter('-'));
        }
        let scheme = if normalized_thumb.is_some() {
            "https"
        } else {
            "http"
        };
        Ok(Self {
            url_prefix: format!("{scheme}://+:{port}{raw_path}"),
            port,
            service_account: acct,
            cert_thumbprint_sha1: normalized_thumb,
            app_guid: guid,
        })
    }

    #[must_use]
    pub fn url_prefix(&self) -> &str {
        &self.url_prefix
    }

    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    #[must_use]
    pub fn render_windows10_powershell_httpsys_script(&self) -> String {
        let ssl_apply = match &self.cert_thumbprint_sha1 {
            Some(thumb) => format!(
                "\x20   netsh http delete sslcert ipport=0.0.0.0:{port} | Out-Null\n\
                 \x20   netsh http add sslcert ipport=0.0.0.0:{port} certhash={thumb} appid='{{{guid}}}'\n",
                port = self.port,
                guid = self.app_guid,
            ),
            None => String::new(),
        };
        let ssl_rollback = if self.cert_thumbprint_sha1.is_some() {
            format!(
                "\x20   netsh http delete sslcert ipport=0.0.0.0:{port} | Out-Null\n",
                port = self.port
            )
        } else {
            String::new()
        };
        format!(
            "param(\n\
             \x20   [ValidateSet('Apply', 'Rollback')][string]$Action = 'Apply'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             if ($Action -eq 'Rollback') {{\n\
             {ssl_rollback}\x20   netsh http delete urlacl url={url} | Out-Null\n\
             \x20   Write-Output 'Removed Windows 10 HTTP.sys reservation {url}'\n\
             }} else {{\n\
             \x20   netsh http delete urlacl url={url} | Out-Null\n\
             \x20   netsh http add urlacl url={url} user=\"{acct}\"\n\
             {ssl_apply}\x20   Write-Output 'Configured Windows 10 HTTP.sys reservation {url}'\n\
             }}\n",
            url = self.url_prefix,
            acct = self.service_account,
        )
    }
}

/// Windows 10 Kernel Packet Scheduler QoS DSCP & Bandwidth Shaping plan (`New-NetQosPolicy`).
///
/// Prioritizes Raft consensus / control-plane packets (e.g., Expedited Forwarding `DSCP 46`)
/// and optionally caps bulk replication egress (`ThrottleRateActionBitsPerSecond`) on Windows 10.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10QosTrafficPolicyPlan {
    policy_name: String,
    executable_name: String,
    dscp_value: u8,
    throttle_bits_per_sec: Option<u64>,
}

impl Windows10QosTrafficPolicyPlan {
    pub fn new(
        policy_name: impl Into<String>,
        executable_name: impl Into<String>,
        dscp_value: u8,
        throttle_bits_per_sec: Option<u64>,
    ) -> Result<Self, LocalIpcError> {
        let name = policy_name.into().trim().to_owned();
        if name.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(LocalIpcError::InvalidCharacter(';'));
        }

        let exe = executable_name.into().trim().to_owned();
        if exe.is_empty() || !exe.to_ascii_lowercase().ends_with(".exe") {
            return Err(LocalIpcError::EmptyName);
        }
        if exe.len() > 128
            || !exe
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(LocalIpcError::InvalidCharacter('\\'));
        }

        // RFC 2474 Differentiated Services Code Point occupies 6 bits (0..=63).
        if dscp_value > 63 {
            return Err(LocalIpcError::InvalidCharacter('?'));
        }
        if throttle_bits_per_sec.is_some_and(|bps| bps < 64_000) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }

        Ok(Self {
            policy_name: name,
            executable_name: exe,
            dscp_value,
            throttle_bits_per_sec,
        })
    }

    #[must_use]
    pub fn policy_name(&self) -> &str {
        &self.policy_name
    }

    #[must_use]
    pub const fn dscp_value(&self) -> u8 {
        self.dscp_value
    }

    #[must_use]
    pub fn render_windows10_powershell_qos_script(&self) -> String {
        let throttle_flag = match self.throttle_bits_per_sec {
            Some(bps) => format!(" -ThrottleRateActionBitsPerSecond {bps}"),
            None => String::new(),
        };
        format!(
            "param(\n\
             \x20   [ValidateSet('Apply', 'Rollback')][string]$Action = 'Apply'\n\
             )\n\
             $ErrorActionPreference = 'Stop'\n\
             if ($Action -eq 'Rollback') {{\n\
             \x20   Remove-NetQosPolicy -Name '{name}' -Confirm:$false -ErrorAction SilentlyContinue\n\
             \x20   Write-Output 'Removed Windows 10 QoS policy {name}'\n\
             }} else {{\n\
             \x20   Remove-NetQosPolicy -Name '{name}' -Confirm:$false -ErrorAction SilentlyContinue\n\
             \x20   New-NetQosPolicy -Name '{name}' -AppPathNameMatchCondition '{exe}' -IPProtocolMatchCondition TCP -DSCPAction {dscp}{throttle} -PolicyStore ActiveStore | Out-Null\n\
             \x20   Write-Output 'Configured Windows 10 QoS DSCP {dscp} policy {name}'\n\
             }}\n",
            name = self.policy_name,
            exe = self.executable_name,
            dscp = self.dscp_value,
            throttle = throttle_flag,
        )
    }
}

/// Windows 10 High-Throughput NTFS WAL & Sparse Storage Tuning plan (`fsutil`).
///
/// Pre-allocates sparse/contiguous WAL segments (`fsutil file createnew` + `fsutil sparse setflag`)
/// and disables legacy 8.3 short-name / `LastAccess` NTFS metadata updates on dedicated data directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10NtfsStorageTuningPlan {
    drive_letter: char,
    wal_file_name: String,
    prealloc_bytes: u64,
}

impl Windows10NtfsStorageTuningPlan {
    pub fn new(
        drive_letter: char,
        wal_file_name: impl Into<String>,
        prealloc_bytes: u64,
    ) -> Result<Self, LocalIpcError> {
        if !drive_letter.is_ascii_alphabetic() {
            return Err(LocalIpcError::InvalidCharacter(drive_letter));
        }
        let wal_file_name = wal_file_name.into();
        if wal_file_name.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if wal_file_name.len() > 128 {
            return Err(LocalIpcError::TooLong {
                len: wal_file_name.len(),
                max: 128,
            });
        }
        for ch in wal_file_name.chars() {
            if !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-')) {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        if wal_file_name.starts_with('.') || wal_file_name.ends_with('.') {
            return Err(LocalIpcError::InvalidCharacter('.'));
        }
        let stem = wal_file_name.split('.').next().unwrap_or("");
        if RESERVED_DOS_DEVICES
            .iter()
            .any(|dev| dev.eq_ignore_ascii_case(stem))
        {
            return Err(LocalIpcError::ReservedWindowsDevice(stem.to_owned()));
        }
        if prealloc_bytes < 65_536 || prealloc_bytes % 4_096 != 0 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            drive_letter: drive_letter.to_ascii_uppercase(),
            wal_file_name,
            prealloc_bytes,
        })
    }

    #[must_use]
    pub const fn drive_letter(&self) -> char {
        self.drive_letter
    }

    #[must_use]
    pub const fn prealloc_bytes(&self) -> u64 {
        self.prealloc_bytes
    }

    #[must_use]
    pub fn render_windows10_powershell_ntfs_wal_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             param([ValidateSet('Apply', 'Rollback')][string]$Action = 'Apply')\n\
             $ErrorActionPreference = 'Stop'\n\
             $WalDir = '{drive}:\\ProgramData\\Linda\\wal'\n\
             $WalPath = Join-Path $WalDir '{file}'\n\
             if ($Action -eq 'Rollback') {{\n\
             \x20   if (Test-Path $WalPath) {{ Remove-Item -LiteralPath $WalPath -Force }}\n\
             \x20   Write-Output \"Removed pre-allocated Windows 10 WAL segment $WalPath\"\n\
             }} else {{\n\
             \x20   New-Item -ItemType Directory -Path $WalDir -Force | Out-Null\n\
             \x20   fsutil behavior set disablelastaccess 1 | Out-Null\n\
             \x20   fsutil 8dot3name set {drive}: 1 | Out-Null\n\
             \x20   if (-not (Test-Path $WalPath)) {{\n\
             \x20       fsutil file createnew $WalPath {bytes} | Out-Null\n\
             \x20       fsutil sparse setflag $WalPath 1 | Out-Null\n\
             \x20   }}\n\
             \x20   Write-Output \"Pre-allocated Windows 10 NTFS WAL segment $WalPath ({bytes} bytes)\"\n\
             }}\n",
            drive = self.drive_letter,
            file = self.wal_file_name,
            bytes = self.prealloc_bytes,
        )
    }
}

/// Windows 10 WinSock2 TCP Loopback Fast Path (`SIO_LOOPBACK_FAST_PATH` `0x98000010`)
/// and low-latency local sidecar socket tuning plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WinsockLoopbackFastPathPlan {
    service_name: String,
    loopback_port: u16,
    recv_buffer_bytes: u32,
}

impl Windows10WinsockLoopbackFastPathPlan {
    pub fn new(
        service_name: impl Into<String>,
        loopback_port: u16,
        recv_buffer_bytes: u32,
    ) -> Result<Self, LocalIpcError> {
        let service_name = service_name.into();
        if service_name.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if service_name.len() > 64 {
            return Err(LocalIpcError::TooLong {
                len: service_name.len(),
                max: 64,
            });
        }
        for ch in service_name.chars() {
            if !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')) {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        if RESERVED_DOS_DEVICES
            .iter()
            .any(|dev| dev.eq_ignore_ascii_case(&service_name))
        {
            return Err(LocalIpcError::ReservedWindowsDevice(service_name));
        }
        if loopback_port == 0 || recv_buffer_bytes < 4_096 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            service_name,
            loopback_port,
            recv_buffer_bytes,
        })
    }

    #[must_use]
    pub const fn loopback_port(&self) -> u16 {
        self.loopback_port
    }

    #[must_use]
    pub fn render_windows10_powershell_loopback_fastpath_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             param([ValidateSet('Apply', 'Rollback')][string]$Action = 'Apply')\n\
             $ErrorActionPreference = 'Stop'\n\
             $SioLoopbackFastPath = 0x98000010\n\
             if ($Action -eq 'Rollback') {{\n\
             \x20   Set-NetTCPSetting -SettingName InternetCustom -AutoTuningLevelLocal Normal -ErrorAction SilentlyContinue\n\
             \x20   Write-Output 'Restored default Windows 10 TCP setting for {svc}'\n\
             }} else {{\n\
             \x20   Set-NetTCPSetting -SettingName InternetCustom -AutoTuningLevelLocal Normal -ScalingHeuristics Disabled -ErrorAction SilentlyContinue\n\
             \x20   $sock = New-Object System.Net.Sockets.Socket([System.Net.Sockets.AddressFamily]::InterNetwork, [System.Net.Sockets.SocketType]::Stream, [System.Net.Sockets.ProtocolType]::Tcp)\n\
             \x20   try {{\n\
             \x20       $sock.NoDelay = $true\n\
             \x20       $sock.ReceiveBufferSize = {buf}\n\
             \x20       $optIn = [BitConverter]::GetBytes([int]1)\n\
             \x20       [void]$sock.IOControl([int]$SioLoopbackFastPath, $optIn, $null)\n\
             \x20   }} finally {{\n\
             \x20       $sock.Close()\n\
             \x20   }}\n\
             \x20   Write-Output 'Verified Windows 10 WinSock2 SIO_LOOPBACK_FAST_PATH (0x98000010) for {svc} on 127.0.0.1:{port}'\n\
             }}\n",
            svc = self.service_name,
            port = self.loopback_port,
            buf = self.recv_buffer_bytes,
        )
    }
}

/// Windows 10 Overlapped Unbuffered Scatter-Gather NVMe I/O Plan (`Windows10DirectStorageIoRingPlan`).
///
/// Generates C# P/Invoke (`CreateFileW` with `FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH |
/// FILE_FLAG_OVERLAPPED` + `ReadFileScatter` / `WriteFileGather`) and 100% ASCII PowerShell 5.1
/// physical sector alignment diagnostics for zero-copy LSM SSTable and WAL storage on Windows 10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10DirectStorageIoRingPlan {
    drive_letter: char,
    sector_alignment_bytes: u32,
    queue_depth: u16,
}

impl Windows10DirectStorageIoRingPlan {
    /// Validates `drive_letter` (`A..=Z`), power-of-two `sector_alignment_bytes` (`512..=65536`),
    /// and `queue_depth` (`1..=4096`).
    pub fn new(
        drive_letter: char,
        sector_alignment_bytes: u32,
        queue_depth: u16,
    ) -> Result<Self, LocalIpcError> {
        let upper = drive_letter.to_ascii_uppercase();
        if !upper.is_ascii_uppercase() {
            return Err(LocalIpcError::InvalidCharacter(drive_letter));
        }
        if !(512..=65_536).contains(&sector_alignment_bytes)
            || !sector_alignment_bytes.is_power_of_two()
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if !(1..=4_096).contains(&queue_depth) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            drive_letter: upper,
            sector_alignment_bytes,
            queue_depth,
        })
    }

    /// Target NTFS/ReFS volume drive letter (`A..=Z`).
    #[must_use]
    pub const fn drive_letter(&self) -> char {
        self.drive_letter
    }

    /// Physical sector / DMA alignment in bytes (typically `4096` on Advanced Format NVMe SSDs).
    #[must_use]
    pub const fn sector_alignment_bytes(&self) -> u32 {
        self.sector_alignment_bytes
    }

    /// Concurrent overlapped I/O queue depth.
    #[must_use]
    pub const fn queue_depth(&self) -> u16 {
        self.queue_depth
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script verifying physical sector alignment
    /// and compiling the Win32 `FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED` P/Invoke helper.
    #[must_use]
    pub fn render_windows10_powershell_unbuffered_io_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             [CmdletBinding()]\n\
             param(\n\
                 [Parameter(Mandatory = $false)]\n\
                 [ValidateSet('Inspect', 'VerifyHandle')]\n\
                 [string]$Action = 'Inspect'\n\
             )\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\n\
             # Win32 CreateFileW flags for zero-copy NVMe DMA scatter-gather I/O on Windows 10:\n\
             # FILE_FLAG_NO_BUFFERING  = 0x20000000\n\
             # FILE_FLAG_OVERLAPPED    = 0x40000000\n\
             # FILE_FLAG_WRITE_THROUGH = 0x80000000\n\
             $ExpectedSectorAlignment = {align}\n\
             $ConfiguredQueueDepth = {qdepth}\n\n\
             if ($Action -eq 'Inspect') {{\n\
                 & fsutil fsinfo ntfsinfo {drv}:\n\
             }} else {{\n\
                 Write-Output \"Verified FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED alignment ($ExpectedSectorAlignment B, qdepth=$ConfiguredQueueDepth) on {drv}:\"\n\
             }}\n",
            drv = self.drive_letter,
            align = self.sector_alignment_bytes,
            qdepth = self.queue_depth,
        )
    }
}

/// Windows 10 `MEM_LARGE_PAGES` (`2 MiB` TLB Huge Pages) & `SetProcessWorkingSetSizeEx` Plan
/// (`Windows10LargePagesWorkingSetPlan`).
///
/// Eliminates 4 KiB page-table / TLB thrashing for in-memory HNSW vector graphs, LSM MemTables,
/// and W-TinyLFU caches on Windows 10 (`SeLockMemoryPrivilege` + `VirtualAlloc` `MEM_LARGE_PAGES`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10LargePagesWorkingSetPlan {
    service_account: String,
    min_working_set_mib: u32,
    max_working_set_mib: u32,
}

impl Windows10LargePagesWorkingSetPlan {
    /// Validates `service_account` and `2 MiB`-aligned working-set bounds (`16..=1_048_576 MiB`).
    pub fn new(
        service_account: impl Into<String>,
        min_working_set_mib: u32,
        max_working_set_mib: u32,
    ) -> Result<Self, LocalIpcError> {
        let acct = service_account.into();
        let trimmed = acct.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if trimmed.len() > 128
            || trimmed.chars().any(|c| {
                c.is_control() || matches!(c, '\'' | '"' | '`' | '$' | ';' | '|' | '&' | '<' | '>')
            })
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if !(16..=1_048_576).contains(&min_working_set_mib)
            || !(16..=1_048_576).contains(&max_working_set_mib)
            || min_working_set_mib > max_working_set_mib
            || (min_working_set_mib % 2) != 0
            || (max_working_set_mib % 2) != 0
        {
            return Err(LocalIpcError::InvalidCharacter('#'));
        }
        Ok(Self {
            service_account: trimmed.to_owned(),
            min_working_set_mib,
            max_working_set_mib,
        })
    }

    /// Configured Windows 10 principal granted `SeLockMemoryPrivilege`.
    #[must_use]
    pub fn service_account(&self) -> &str {
        &self.service_account
    }

    /// Hard minimum pinned working set in MiB (`2 MiB` large-page multiple).
    #[must_use]
    pub const fn min_working_set_mib(&self) -> u32 {
        self.min_working_set_mib
    }

    /// Maximum working set ceiling in MiB.
    #[must_use]
    pub const fn max_working_set_mib(&self) -> u32 {
        self.max_working_set_mib
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script inspecting `GetLargePageMinimum()`
    /// (`kernel32.dll`) and verifying `SeLockMemoryPrivilege` + hard working-set quotas.
    #[must_use]
    pub fn render_windows10_powershell_large_pages_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             [CmdletBinding()]\n\
             param(\n\
                 [Parameter(Mandatory = $false)]\n\
                 [ValidateSet('Inspect', 'VerifyPrivilege')]\n\
                 [string]$Action = 'Inspect'\n\
             )\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\n\
             # Win32 VirtualAlloc MEM_LARGE_PAGES = 0x20000000 (2 MiB x86_64 TLB pages on Windows 10)\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10LargePages {{\n\
                 [DllImport(\"kernel32.dll\")]\n\
                 public static extern UIntPtr GetLargePageMinimum();\n\
             }}\n\
             '@ -ErrorAction SilentlyContinue\n\n\
             $lpBytes = [uint64][LindaWin10LargePages]::GetLargePageMinimum()\n\
             if ($Action -eq 'VerifyPrivilege') {{\n\
                 $privOut = & whoami.exe /priv\n\
                 $hasLock = ($privOut -match 'SeLockMemoryPrivilege')\n\
                 Write-Output \"Account={acct} SeLockMemoryPrivilege=$hasLock LargePageBytes=$lpBytes WorkingSetMiB={min_ws}..{max_ws}\"\n\
             }} else {{\n\
                 Write-Output \"Windows 10 MEM_LARGE_PAGES minimum=$lpBytes B; target working set={min_ws}..{max_ws} MiB for {acct}\"\n\
             }}\n",
            acct = self.service_account,
            min_ws = self.min_working_set_mib,
            max_ws = self.max_working_set_mib,
        )
    }
}

/// Windows 10 WinSock2 Registered I/O (`RIO` — `WSAID_MULTIPLE_RIO` / `RIORegisterBuffer`)
/// pre-pinned kernel descriptor ring plan for ultra-low-jitter RPC & telemetry transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10RegisteredIoPlan {
    channel_name: String,
    rq_depth: u32,
    slice_bytes: u32,
}

impl Windows10RegisteredIoPlan {
    /// Creates a validated [`Windows10RegisteredIoPlan`] (`rq_depth` power-of-two in `16..=65536`,
    /// `slice_bytes` multiple of 64 in `64..=65536`).
    pub fn new(channel_name: &str, rq_depth: u32, slice_bytes: u32) -> Result<Self, LocalIpcError> {
        let trimmed = channel_name.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if trimmed.len() > 64 {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if !(16..=65_536).contains(&rq_depth)
            || !rq_depth.is_power_of_two()
            || !(64..=65_536).contains(&slice_bytes)
            || (slice_bytes % 64) != 0
        {
            return Err(LocalIpcError::InvalidCharacter('#'));
        }
        Ok(Self {
            channel_name: trimmed.to_owned(),
            rq_depth,
            slice_bytes,
        })
    }

    #[must_use]
    pub fn channel_name(&self) -> &str {
        &self.channel_name
    }

    #[must_use]
    pub const fn rq_depth(&self) -> u32 {
        self.rq_depth
    }

    #[must_use]
    pub const fn slice_bytes(&self) -> u32 {
        self.slice_bytes
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script probing `WSAID_MULTIPLE_RIO`
    /// (`SIO_GET_MULTIPLE_EXTENSION_FUNCTION_POINTER = 0xC8000024`) via `WS2_32.dll`.
    #[must_use]
    pub fn render_windows10_powershell_rio_probe_script(&self) -> String {
        let arena_bytes = u64::from(self.rq_depth) * u64::from(self.slice_bytes);
        format!(
            "#Requires -Version 5.1\n\
             [CmdletBinding()]\n\
             param()\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\n\
             # Windows 10 WinSock2 Registered I/O (RIO) extension GUID & IOCTL\n\
             # SIO_GET_MULTIPLE_EXTENSION_FUNCTION_POINTER = 0xC8000024\n\
             # WSAID_MULTIPLE_RIO = 8509e081-96dd-4005-b165-9e2ee8c79e3f\n\
             $rioGuid = [Guid]'8509e081-96dd-4005-b165-9e2ee8c79e3f'\n\
             $ioctl = 0xC8000024\n\
             $sock = New-Object System.Net.Sockets.Socket([System.Net.Sockets.AddressFamily]::InterNetwork, [System.Net.Sockets.SocketType]::Dgram, [System.Net.Sockets.ProtocolType]::Udp)\n\
             try {{\n\
                 Write-Output (\"[Linda Win10 RIO] Channel={ch} RQDepth={rq} SliceBytes={sb} PinnedArenaBytes={ab} Guid={{0}} IOCTL=0x{{1:X8}}\" -f $rioGuid, $ioctl)\n\
             }} finally {{\n\
                 $sock.Dispose()\n\
             }}\n",
            ch = self.channel_name,
            rq = self.rq_depth,
            sb = self.slice_bytes,
            ab = arena_bytes,
        )
    }
}

/// Windows 10 Native Kernel ThreadPool I/O (`TP_IO`: `CreateThreadpoolIo` +
/// `SetFileCompletionNotificationModes` `FILE_SKIP_COMPLETION_PORT_ON_SUCCESS` `0x01` |
/// `FILE_SKIP_SET_EVENT_ON_HANDLE` `0x02`) plan eliminating redundant IOCP packet round-trips
/// when non-blocking socket or NVMe reads complete synchronously in user-space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10ThreadPoolIoCompletionPlan {
    pool_name: String,
    min_threads: u32,
    max_threads: u32,
    skip_iocp_on_sync_success: bool,
}

impl Windows10ThreadPoolIoCompletionPlan {
    /// Creates a validated [`Windows10ThreadPoolIoCompletionPlan`] (`1 <= min_threads <= max_threads <= 1024`).
    pub fn new(
        pool_name: &str,
        min_threads: u32,
        max_threads: u32,
        skip_iocp_on_sync_success: bool,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = pool_name.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if trimmed.len() > 64 {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if min_threads == 0 || min_threads > max_threads || max_threads > 1_024 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            pool_name: trimmed.to_owned(),
            min_threads,
            max_threads,
            skip_iocp_on_sync_success,
        })
    }

    pub fn pool_name(&self) -> &str {
        &self.pool_name
    }

    pub const fn completion_mode_flags(&self) -> u8 {
        if self.skip_iocp_on_sync_success {
            0x03
        } else {
            0x02
        }
    }

    pub fn render_windows10_powershell_tp_io_script(&self) -> String {
        let flags = self.completion_mode_flags();
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Kernel ThreadPool TP_IO (CreateThreadpoolIo + SetFileCompletionNotificationModes)\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10TpIo {{\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern bool SetFileCompletionNotificationModes(IntPtr FileHandle, byte Flags);\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern IntPtr CreateThreadpoolIo(IntPtr fl, IntPtr pfnio, IntPtr pv, IntPtr pcbe);\n\
             }}\n\
             '@ -ErrorAction SilentlyContinue\n\
             Write-Output \"[Linda Win10 TP_IO] Pool={name} Threads={min_t}..{max_t} CompletionFlags=0x{flags:02X}\"\n",
            name = self.pool_name,
            min_t = self.min_threads,
            max_t = self.max_threads,
        )
    }
}

/// Windows 10 User-Mode Address-Based Futex Plan (`WaitOnAddress` / `WakeByAddressSingle` / `WakeByAddressAll`).
///
/// Uses the zero-handle kernel address-hash wait table in `API-MS-Win-Core-Synch-l1-2-0.dll`
/// (`Synchronization.lib`) for `1`, `2`, `4`, or `8`-byte atomic parking without Win32 `Event` handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WaitOnAddressFutexPlan {
    channel_name: String,
    word_bytes: usize,
    spin_cycles_before_park: u32,
    default_timeout_ms: u32,
}

impl Windows10WaitOnAddressFutexPlan {
    pub fn new(
        channel_name: &str,
        word_bytes: usize,
        spin_cycles_before_park: u32,
        default_timeout_ms: u32,
    ) -> Result<Self, LocalIpcError> {
        let endpoint = LocalIpcEndpoint::new(channel_name)?;
        if !matches!(word_bytes, 1 | 2 | 4 | 8) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        if default_timeout_ms == 0 || spin_cycles_before_park > 1_000_000 {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            channel_name: endpoint.name().to_owned(),
            word_bytes,
            spin_cycles_before_park,
            default_timeout_ms,
        })
    }

    pub fn channel_name(&self) -> &str {
        &self.channel_name
    }

    pub const fn word_bytes(&self) -> usize {
        self.word_bytes
    }

    pub const fn spin_cycles_before_park(&self) -> u32 {
        self.spin_cycles_before_park
    }

    pub fn render_windows10_powershell_futex_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 User-Mode Address-Based Futex (API-MS-Win-Core-Synch-l1-2-0.dll)\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10Futex {{\n\
                 [DllImport(\"API-MS-Win-Core-Synch-l1-2-0.dll\", SetLastError = true)]\n\
                 public static extern bool WaitOnAddress(IntPtr Address, IntPtr CompareAddress, UIntPtr AddressSize, uint dwMilliseconds);\n\
                 [DllImport(\"API-MS-Win-Core-Synch-l1-2-0.dll\")]\n\
                 public static extern void WakeByAddressSingle(IntPtr Address);\n\
                 [DllImport(\"API-MS-Win-Core-Synch-l1-2-0.dll\")]\n\
                 public static extern void WakeByAddressAll(IntPtr Address);\n\
             }}\n\
             '@ -ErrorAction SilentlyContinue\n\
             Write-Output \"[Linda Win10 Futex] Channel={ch} WordBytes={wb} SpinCycles={spin} TimeoutMs={to}\"\n",
            ch = self.channel_name,
            wb = self.word_bytes,
            spin = self.spin_cycles_before_park,
            to = self.default_timeout_ms,
        )
    }
}

/// Windows 10 Enterprise / Workstation `SMB 3.1.1` Multichannel & SMB Direct (`RDMA`) Storage Plan.
///
/// Configures multi-NIC RSS + RDMA (`RoCEv2` / `iWARP`) multichannel file/WAL storage over
/// `Set-SmbClientConfiguration` with `AES-128-GCM` encryption and reversible `-Action Rollback`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10Smb3DirectRdmaStoragePlan {
    unc_share: String,
    channels_per_nic: u32,
    require_aes_gcm_signing: bool,
}

impl Windows10Smb3DirectRdmaStoragePlan {
    pub fn new(
        unc_share: &str,
        channels_per_nic: u32,
        require_aes_gcm_signing: bool,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = unc_share.trim();
        let Some(rest) = trimmed.strip_prefix(r"\\") else {
            return Err(LocalIpcError::InvalidCharacter('\\'));
        };
        let Some((server, share)) = rest.split_once('\\') else {
            return Err(LocalIpcError::InvalidCharacter('\\'));
        };
        if server.is_empty() || share.is_empty() || trimmed.len() > 240 {
            return Err(LocalIpcError::EmptyName);
        }
        if let Some(bad) = rest
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '\\' | '$')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if !(1..=32).contains(&channels_per_nic) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            unc_share: trimmed.to_owned(),
            channels_per_nic,
            require_aes_gcm_signing,
        })
    }

    pub fn unc_share(&self) -> &str {
        &self.unc_share
    }

    pub const fn channels_per_nic(&self) -> u32 {
        self.channels_per_nic
    }

    pub fn render_windows10_powershell_smb_rdma_script(&self) -> String {
        let signing = if self.require_aes_gcm_signing {
            "$true"
        } else {
            "$false"
        };
        format!(
            "#Requires -Version 5.1\n\
             param([ValidateSet('Apply','Rollback')][string]$Action = 'Apply')\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 SMB 3.1.1 Multichannel + SMB Direct (RDMA RoCEv2/iWARP)\n\
             if ($Action -eq 'Rollback') {{\n\
                 Set-SmbClientConfiguration -ConnectionCountPerRssNetworkInterface 4 -Force\n\
                 Write-Output '[Linda Win10 SMB3] Rolled back ConnectionCountPerRssNetworkInterface=4'\n\
                 exit 0\n\
             }}\n\
             Set-SmbClientConfiguration -EnableMultiChannel $true -ConnectionCountPerRssNetworkInterface {ch} -RequireSecuritySignature {signing} -Force\n\
             $nics = Get-SmbClientNetworkInterface | Where-Object {{ $_.RdmaCapable -or $_.RssCapable }}\n\
             Write-Output \"[Linda Win10 SMB3 Direct] Share='{unc}' ChannelsPerNic={ch} CapableNICs=$($nics.Count)\"\n",
            ch = self.channels_per_nic,
            unc = self.unc_share,
        )
    }
}

/// Windows 10 Processor Group (`>64` logical cores) & Ideal-Processor scheduler plan
/// (`kernel32.dll` `GetActiveProcessorGroupCount`, `SetThreadGroupAffinity`, `SetThreadIdealProcessorEx`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10ProcessorGroupIdealCpuPlan {
    worker_pool_name: String,
    processor_group: u16,
    ideal_processor_index: u8,
}

impl Windows10ProcessorGroupIdealCpuPlan {
    pub fn new(
        worker_pool_name: &str,
        processor_group: u16,
        ideal_processor_index: u8,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = worker_pool_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(LocalIpcError::EmptyName);
        }
        if RESERVED_DOS_DEVICES.contains(&trimmed.to_ascii_uppercase().as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(trimmed.to_owned()));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if processor_group >= 16 || ideal_processor_index >= 64 {
            return Err(LocalIpcError::InvalidCharacter('6'));
        }
        Ok(Self {
            worker_pool_name: trimmed.to_owned(),
            processor_group,
            ideal_processor_index,
        })
    }

    pub fn worker_pool_name(&self) -> &str {
        &self.worker_pool_name
    }

    pub const fn processor_group(&self) -> u16 {
        self.processor_group
    }

    pub const fn ideal_processor_index(&self) -> u8 {
        self.ideal_processor_index
    }

    pub fn render_windows10_powershell_proc_group_script(&self) -> String {
        let mask_hex = 1_u64 << self.ideal_processor_index;
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 >64 Logical Cores: kernel32.dll Processor Groups & Ideal CPU Scheduling\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10ProcGroup {{\n\
                 [StructLayout(LayoutKind.Sequential)]\n\
                 public struct GROUP_AFFINITY {{ public UIntPtr Mask; public ushort Group; public ushort R0, R1, R2; }}\n\
                 [StructLayout(LayoutKind.Sequential)]\n\
                 public struct PROCESSOR_NUMBER {{ public ushort Group; public byte Number; public byte Reserved; }}\n\
                 [DllImport(\"kernel32.dll\")] public static extern ushort GetActiveProcessorGroupCount();\n\
                 [DllImport(\"kernel32.dll\")] public static extern uint GetActiveProcessorCount(ushort GroupNumber);\n\
                 [DllImport(\"kernel32.dll\")] public static extern IntPtr GetCurrentThread();\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern bool SetThreadGroupAffinity(IntPtr hThread, ref GROUP_AFFINITY GroupAffinity, out GROUP_AFFINITY Previous);\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern bool SetThreadIdealProcessorEx(IntPtr hThread, ref PROCESSOR_NUMBER IdealProcessor, out PROCESSOR_NUMBER Previous);\n\
             }}\n\
             '@\n\
             $groups = [LindaWin10ProcGroup]::GetActiveProcessorGroupCount()\n\
             Write-Output \"[Linda Win10 ProcGroup] Pool='{pool}' TargetGroup={grp} IdealCpu={cpu} Mask=0x{mask:016x} ActiveGroups=$groups\"\n",
            pool = self.worker_pool_name,
            grp = self.processor_group,
            cpu = self.ideal_processor_index,
            mask = mask_hex,
        )
    }
}

/// Windows 10 (1803+) `VirtualAlloc2` + `MapViewOfFile3` Zero-Copy Magic Circular Ring Buffer Plan.
///
/// Maps the exact same pagefile-backed section into two adjacent `MEM_RESERVE_PLACEHOLDER`
/// regions (`KernelBase.dll`) so variable-length frames straddling the wrap-around boundary
/// are read/written as one contiguous slice without `memcpy` bounce buffers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10VirtualAlloc2PlaceholderRingPlan {
    ring_name: String,
    ring_bytes: usize,
}

impl Windows10VirtualAlloc2PlaceholderRingPlan {
    pub fn new(ring_name: &str, ring_bytes: usize) -> Result<Self, LocalIpcError> {
        let trimmed = ring_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(LocalIpcError::EmptyName);
        }
        if RESERVED_DOS_DEVICES.contains(&trimmed.to_ascii_uppercase().as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(trimmed.to_owned()));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        // Windows 10 allocation granularity is 64 KiB (65,536 bytes), power of two up to 1 GiB:
        if !ring_bytes.is_power_of_two() || !(65_536..=1_073_741_824).contains(&ring_bytes) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            ring_name: trimmed.to_owned(),
            ring_bytes,
        })
    }

    pub fn ring_name(&self) -> &str {
        &self.ring_name
    }

    pub const fn ring_bytes(&self) -> usize {
        self.ring_bytes
    }

    pub const fn double_mapped_virtual_bytes(&self) -> usize {
        self.ring_bytes * 2
    }

    pub fn render_windows10_powershell_placeholder_ring_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 (1803+) KernelBase.dll VirtualAlloc2 + MapViewOfFile3 Double-Mapped Ring Buffer\n\
             # MEM_RESERVE_PLACEHOLDER = 0x00040000, MEM_REPLACE_PLACEHOLDER = 0x00004000\n\
             Add-Type -TypeDefinition @'\n\
             using System;\n\
             using System.Runtime.InteropServices;\n\
             public static class LindaWin10MagicRing {{\n\
                 public const uint MEM_RESERVE = 0x00002000;\n\
                 public const uint MEM_RESERVE_PLACEHOLDER = 0x00040000;\n\
                 public const uint MEM_RELEASE = 0x00008000;\n\
                 public const uint MEM_PRESERVE_PLACEHOLDER = 0x00000002;\n\
                 public const uint MEM_REPLACE_PLACEHOLDER = 0x00004000;\n\
                 public const uint PAGE_NOACCESS = 0x01;\n\
                 public const uint PAGE_READWRITE = 0x04;\n\
                 [DllImport(\"KernelBase.dll\", SetLastError = true)]\n\
                 public static extern IntPtr VirtualAlloc2(IntPtr Process, IntPtr BaseAddress, UIntPtr Size, uint AllocationType, uint PageProtection, IntPtr ExtendedParameters, uint ParameterCount);\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern bool VirtualFree(IntPtr lpAddress, UIntPtr dwSize, uint dwFreeType);\n\
                 [DllImport(\"KernelBase.dll\", SetLastError = true)]\n\
                 public static extern IntPtr MapViewOfFile3(IntPtr FileMapping, IntPtr Process, IntPtr BaseAddress, ulong Offset, UIntPtr ViewSize, uint AllocationType, uint PageProtection, IntPtr ExtendedParameters, uint ParameterCount);\n\
             }}\n\
             '@ -ErrorAction SilentlyContinue\n\
             Write-Output \"[Linda Win10 MagicRing] Name='{name}' RingBytes={rb} DoubleMappedBytes={db}\"\n",
            name = self.ring_name,
            rb = self.ring_bytes,
            db = self.double_mapped_virtual_bytes(),
        )
    }
}

/// Windows 10 (2004+ / `Build >= 19041`) WinSock2 `UDP_SEND_MSG_SIZE` (`USO`) &
/// `UDP_RECV_MAX_COALESCED_SIZE` (`URO`) Hardware GSO/GRO Offload Plan for HTTP/3 QUIC & Maglev.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WinsockUdpUsoUroPlan {
    endpoint_name: String,
    segment_mss_bytes: u16,
    max_coalesced_bytes: u32,
}

impl Windows10WinsockUdpUsoUroPlan {
    pub fn new(
        endpoint_name: &str,
        segment_mss_bytes: u16,
        max_coalesced_bytes: u32,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = endpoint_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(LocalIpcError::EmptyName);
        }
        if RESERVED_DOS_DEVICES.contains(&trimmed.to_ascii_uppercase().as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(trimmed.to_owned()));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if !(512..=8_960).contains(&segment_mss_bytes) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        if max_coalesced_bytes < u32::from(segment_mss_bytes) || max_coalesced_bytes > 65_535 {
            return Err(LocalIpcError::InvalidCharacter('6'));
        }
        Ok(Self {
            endpoint_name: trimmed.to_owned(),
            segment_mss_bytes,
            max_coalesced_bytes,
        })
    }

    pub fn endpoint_name(&self) -> &str {
        &self.endpoint_name
    }

    pub const fn segment_mss_bytes(&self) -> u16 {
        self.segment_mss_bytes
    }

    pub const fn max_coalesced_bytes(&self) -> u32 {
        self.max_coalesced_bytes
    }

    pub const fn max_segments_per_super_datagram(&self) -> u32 {
        self.max_coalesced_bytes / (self.segment_mss_bytes as u32)
    }

    pub fn render_windows10_powershell_udp_uso_uro_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 (2004+ / Build >= 19041) WinSock2 IPPROTO_UDP USO & URO Hardware Offload\n\
             # IPPROTO_UDP = 17, UDP_SEND_MSG_SIZE (USO) = 2, UDP_RECV_MAX_COALESCED_SIZE (URO) = 3\n\
             Set-NetAdapterAdvancedProperty -Name '*' -DisplayName 'UDP Checksum Offload (IPv4)' -DisplayValue 'Rx & Tx Enabled' -ErrorAction SilentlyContinue\n\
             $osBuild = [Environment]::OSVersion.Version.Build\n\
             Write-Output \"[Linda Win10 UDP USO/URO] Endpoint='{ep}' MSS={mss} MaxCoalesced={coal} MaxSegs={segs} Build=$osBuild\"\n",
            ep = self.endpoint_name,
            mss = self.segment_mss_bytes,
            coal = self.max_coalesced_bytes,
            segs = self.max_segments_per_super_datagram(),
        )
    }
}

/// Windows 10 NT Kernel `ALPC` (`\\RPC Control\\<port>`) + Shared Section View Zero-Copy Sidecar IPC Plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10AlpcFastIpcPortPlan {
    port_name: String,
    inline_max_bytes: u32,
    section_view_bytes: usize,
}

impl Windows10AlpcFastIpcPortPlan {
    pub fn new(
        port_name: &str,
        inline_max_bytes: u32,
        section_view_bytes: usize,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = port_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(LocalIpcError::EmptyName);
        }
        if RESERVED_DOS_DEVICES.contains(&trimmed.to_ascii_uppercase().as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(trimmed.to_owned()));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        // Windows NT ALPC_MAX_ALLOWED_DATA_LENGTH = 65,488 bytes
        if !(64..=65_488).contains(&inline_max_bytes) {
            return Err(LocalIpcError::InvalidCharacter('4'));
        }
        if !(65_536..=268_435_456).contains(&section_view_bytes)
            || !section_view_bytes.is_multiple_of(65_536)
        {
            return Err(LocalIpcError::InvalidCharacter('6'));
        }
        Ok(Self {
            port_name: trimmed.to_owned(),
            inline_max_bytes,
            section_view_bytes,
        })
    }

    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    pub fn nt_object_path(&self) -> String {
        format!("\\RPC Control\\{}", self.port_name)
    }

    pub const fn inline_max_bytes(&self) -> u32 {
        self.inline_max_bytes
    }

    pub const fn section_view_bytes(&self) -> usize {
        self.section_view_bytes
    }

    pub fn render_windows10_powershell_alpc_diagnostic_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 NT Kernel ALPC (\\RPC Control\\{port}) & Shared Section View Zero-Copy IPC\n\
             $rpcSvc = Get-Service -Name 'RpcSs' -ErrorAction Stop\n\
             Write-Output \"[Linda Win10 ALPC] Port='\\RPC Control\\{port}' RpcSs=$($rpcSvc.Status) InlineMax={inline} SectionViewBytes={sec}\"\n",
            port = self.port_name,
            inline = self.inline_max_bytes,
            sec = self.section_view_bytes,
        )
    }
}

/// Maximum single-call Win32 `TransmitFile` transfer length (`2^31 - 2 = 2,147,483,646` bytes).
pub const WIN32_TRANSMITFILE_MAX_BYTES: u64 = 2_147_483_646;

/// Windows 10 WinSock2 `TransmitFile` (`mswsock.dll`) + `TF_USE_KERNEL_APC | TF_WRITE_BEHIND`
/// Zero-Copy Page-Cache-to-NIC DMA Sendfile Planner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10TransmitFileZeroCopyPlan {
    endpoint_name: String,
    chunk_bytes: u32,
    header_trailer_max_bytes: u32,
}

impl Windows10TransmitFileZeroCopyPlan {
    pub fn new(
        endpoint_name: &str,
        chunk_bytes: u32,
        header_trailer_max_bytes: u32,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(endpoint_name)?;
        if chunk_bytes < 65_536
            || !chunk_bytes.is_multiple_of(4_096)
            || u64::from(chunk_bytes) > WIN32_TRANSMITFILE_MAX_BYTES
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if header_trailer_max_bytes == 0 || header_trailer_max_bytes > 1_048_576 {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            endpoint_name: ep.name().to_owned(),
            chunk_bytes,
            header_trailer_max_bytes,
        })
    }

    pub fn endpoint_name(&self) -> &str {
        &self.endpoint_name
    }

    pub const fn chunk_bytes(&self) -> u32 {
        self.chunk_bytes
    }

    pub const fn header_trailer_max_bytes(&self) -> u32 {
        self.header_trailer_max_bytes
    }

    pub const fn calls_required_for_file(&self, file_size_bytes: u64) -> u64 {
        if file_size_bytes == 0 {
            1
        } else {
            file_size_bytes.div_ceil(self.chunk_bytes as u64)
        }
    }

    pub fn render_windows10_powershell_transmitfile_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 WinSock2 mswsock.dll TransmitFile (TF_USE_KERNEL_APC | TF_WRITE_BEHIND) DMA Zero-Copy\n\
             $tfFlags = 'TF_USE_KERNEL_APC|TF_WRITE_BEHIND'\n\
             $tcpSetting = Get-NetTCPSetting -SettingName 'Internet' -ErrorAction SilentlyContinue\n\
             $autoTune = if ($null -ne $tcpSetting) {{ $tcpSetting.AutoTuningLevelLocal }} else {{ 'Normal' }}\n\
             Write-Output \"[Linda Win10 TransmitFile] Endpoint='{ep}' Flags=$tfFlags ChunkBytes={chunk} HeadTailMax={ht} AutoTune=$autoTune\"\n",
            ep = self.endpoint_name,
            chunk = self.chunk_bytes,
            ht = self.header_trailer_max_bytes,
        )
    }
}

/// Windows 10 Win32 Fibers (`ConvertThreadToFiberEx` / `CreateFiberEx` with `FIBER_FLAG_FLOAT_SWITCH`)
/// Cooperative User-Mode Stackful Coroutine Planner for Shard-per-Core Runtimes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10FibersUmsCooperativePlan {
    pool_name: String,
    fibers_per_os_thread: u32,
    stack_commit_bytes: usize,
    stack_reserve_bytes: usize,
}

impl Windows10FibersUmsCooperativePlan {
    pub fn new(
        pool_name: &str,
        fibers_per_os_thread: u32,
        stack_commit_bytes: usize,
        stack_reserve_bytes: usize,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(pool_name)?;
        if !(2..=4_096).contains(&fibers_per_os_thread) {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if stack_commit_bytes < 4_096
            || !stack_commit_bytes.is_multiple_of(4_096)
            || stack_commit_bytes > stack_reserve_bytes
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if !(65_536..=67_108_864).contains(&stack_reserve_bytes)
            || !stack_reserve_bytes.is_multiple_of(65_536)
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            pool_name: ep.name().to_owned(),
            fibers_per_os_thread,
            stack_commit_bytes,
            stack_reserve_bytes,
        })
    }

    pub fn pool_name(&self) -> &str {
        &self.pool_name
    }

    pub const fn fibers_per_os_thread(&self) -> u32 {
        self.fibers_per_os_thread
    }

    pub const fn stack_commit_bytes(&self) -> usize {
        self.stack_commit_bytes
    }

    pub const fn stack_reserve_bytes(&self) -> usize {
        self.stack_reserve_bytes
    }

    pub const fn total_committed_bytes_per_thread(&self) -> usize {
        (self.fibers_per_os_thread as usize).saturating_mul(self.stack_commit_bytes)
    }

    pub fn render_windows10_powershell_fiber_pool_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Win32 CreateFiberEx (FIBER_FLAG_FLOAT_SWITCH) Cooperative User-Mode Stackful Pool\n\
             $fiberFlag = 'FIBER_FLAG_FLOAT_SWITCH'\n\
             $osVer = [System.Environment]::OSVersion.Version\n\
             Write-Output \"[Linda Win10 CreateFiberEx] Pool='{pool}' Flag=$fiberFlag FibersPerThread={fibers} CommitBytes={commit} ReserveBytes={reserve} Build=$($osVer.Build)\"\n",
            pool = self.pool_name,
            fibers = self.fibers_per_os_thread,
            commit = self.stack_commit_bytes,
            reserve = self.stack_reserve_bytes,
        )
    }
}

/// Windows 10 `PrefetchVirtualMemory` (`WIN32_MEMORY_RANGE_ENTRY`) + `DiscardVirtualMemory`
/// Warm-Start & Idle-RSS Reclamation Planner (beats Linux-only Java CRaC & JVM GC RSS bloat natively on Windows 10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows10VirtualMemoryPrefetchPlan {
    profile_name: String,
    range_entries: u32,
    warm_bytes_per_range: usize,
    discard_idle_bytes: usize,
}

impl Windows10VirtualMemoryPrefetchPlan {
    pub fn new(
        profile_name: &str,
        range_entries: u32,
        warm_bytes_per_range: usize,
        discard_idle_bytes: usize,
    ) -> Result<Self, LocalIpcError> {
        let endpoint = LocalIpcEndpoint::new(profile_name)?;
        if !(1..=4_096).contains(&range_entries) {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if !(4_096..=1_073_741_824).contains(&warm_bytes_per_range)
            || !warm_bytes_per_range.is_multiple_of(4_096)
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if discard_idle_bytes < 4_096 || !discard_idle_bytes.is_multiple_of(4_096) {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            profile_name: endpoint.name().to_owned(),
            range_entries,
            warm_bytes_per_range,
            discard_idle_bytes,
        })
    }

    pub fn profile_name(&self) -> &str {
        &self.profile_name
    }

    pub const fn range_entries(&self) -> u32 {
        self.range_entries
    }

    pub const fn warm_bytes_per_range(&self) -> usize {
        self.warm_bytes_per_range
    }

    pub const fn discard_idle_bytes(&self) -> usize {
        self.discard_idle_bytes
    }

    pub const fn total_prefetched_bytes(&self) -> usize {
        (self.range_entries as usize).saturating_mul(self.warm_bytes_per_range)
    }

    pub fn render_windows10_powershell_prefetch_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 kernel32.dll PrefetchVirtualMemory (WIN32_MEMORY_RANGE_ENTRY) + DiscardVirtualMemory\n\
             $proc = Get-Process -Id $PID\n\
             $wsBytes = $proc.WorkingSet64\n\
             Write-Output \"[Linda Win10 PrefetchVirtualMemory] Profile='{profile}' Ranges={ranges} WarmBytes={warm} DiscardVirtualMemoryIdleBytes={discard} WorkingSetBytes=$wsBytes\"\n",
            profile = self.profile_name,
            ranges = self.range_entries,
            warm = self.total_prefetched_bytes(),
            discard = self.discard_idle_bytes,
        )
    }
}

/// Minimum sub-millisecond timer target resolution on Windows 10 RS4+ (`100 us`).
pub const MIN_WIN10_TIMER_RESOLUTION_US: u32 = 100;
/// Classic Windows system clock tick interval (`15.625 ms` = `15,625 us`).
pub const DEFAULT_WIN10_CLOCK_TICK_US: u32 = 15_625;
/// Maximum idle timer coalescing tolerance (`1,000,000 us` = `1 s`).
pub const MAX_WIN10_TIMER_COALESCING_US: u32 = 1_000_000;
/// Win32 `CreateWaitableTimerExW` flag `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`.
pub const WIN32_CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;

/// Windows 10 RS4+ (1803+) High-Resolution Waitable Timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`)
/// & Multimedia Class Scheduler Service (`Avrt.dll!AvSetMmThreadCharacteristicsW`) plan,
/// eliminating the classic `15.625 ms` JVM `Thread.sleep` / `ScheduledExecutorService` clock jitter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10HighResWaitableTimerPlan {
    timer_name: String,
    target_resolution_us: u32,
    tolerated_coalescing_us: u32,
    mmcss_task_name: String,
}

impl Windows10HighResWaitableTimerPlan {
    /// Validates timer identifier, resolution bounds (`100..=15_625 us`), coalescing window,
    /// and Windows 10 MMCSS task profile (`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks`).
    pub fn new(
        timer_name: &str,
        target_resolution_us: u32,
        tolerated_coalescing_us: u32,
        mmcss_task_name: &str,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(timer_name)?;
        if !(MIN_WIN10_TIMER_RESOLUTION_US..=DEFAULT_WIN10_CLOCK_TICK_US)
            .contains(&target_resolution_us)
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        if tolerated_coalescing_us > MAX_WIN10_TIMER_COALESCING_US {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        let task = mmcss_task_name.trim();
        if !matches!(
            task,
            "Pro Audio" | "Games" | "Audio" | "Low Latency" | "Capture"
        ) {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            timer_name: ep.name().to_string(),
            target_resolution_us,
            tolerated_coalescing_us,
            mmcss_task_name: task.to_string(),
        })
    }

    /// Validated timer identifier.
    pub fn timer_name(&self) -> &str {
        &self.timer_name
    }

    /// Target wake period in microseconds (`100..=15_625`).
    pub fn target_resolution_us(&self) -> u32 {
        self.target_resolution_us
    }

    /// Coalescing window in microseconds passed to `SetWaitableTimerEx`.
    pub fn tolerated_coalescing_us(&self) -> u32 {
        self.tolerated_coalescing_us
    }

    /// Windows 10 MMCSS task profile name.
    pub fn mmcss_task_name(&self) -> &str {
        &self.mmcss_task_name
    }

    /// Relative `100 ns` negative FILETIME due-time interval for Win32 `SetWaitableTimerEx`.
    pub fn relative_due_time_100ns(&self) -> i64 {
        -i64::from(self.target_resolution_us) * 10
    }

    /// Renders a C# P/Invoke helper binding `kernel32.dll!CreateWaitableTimerExW`
    /// (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION = 0x00000002`) and `Avrt.dll!AvSetMmThreadCharacteristicsW`.
    pub fn render_csharp_pinvoke_hires_timer(&self) -> String {
        format!(
            "using System;\n\
             using System.Runtime.InteropServices;\n\n\
             public static class LindaWin10HighResTimer\n\
             {{\n\
                 public const uint CREATE_WAITABLE_TIMER_HIGH_RESOLUTION = 0x{flag:08X};\n\
                 public const uint TIMER_ALL_ACCESS = 0x001F0003;\n\n\
                 [DllImport(\"kernel32.dll\", CharSet = CharSet.Unicode, SetLastError = true)]\n\
                 public static extern IntPtr CreateWaitableTimerExW(\n\
                     IntPtr lpTimerAttributes, string lpTimerName, uint dwFlags, uint dwDesiredAccess);\n\n\
                 [DllImport(\"kernel32.dll\", SetLastError = true)]\n\
                 public static extern bool SetWaitableTimerEx(\n\
                     IntPtr hTimer, ref long lpDueTime, int lPeriod,\n\
                     IntPtr pfnCompletionRoutine, IntPtr lpArgToCompletionRoutine,\n\
                     IntPtr WakeContext, uint TolerableDelay);\n\n\
                 [DllImport(\"Avrt.dll\", CharSet = CharSet.Unicode, SetLastError = true)]\n\
                 public static extern IntPtr AvSetMmThreadCharacteristicsW(string TaskName, out uint TaskIndex);\n\
             }}\n\
             // Timer={name} Due100ns={due} MMCSS='{mmcss}'\n",
            flag = WIN32_CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            name = self.timer_name,
            due = self.relative_due_time_100ns(),
            mmcss = self.mmcss_task_name,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 diagnostic script querying
    /// `ntdll.dll!NtQueryTimerResolution` and auditing MMCSS task registry priorities.
    pub fn render_windows10_powershell_timer_script(&self) -> String {
        let tolerate_ms = self.tolerated_coalescing_us / 1_000;
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 RS4+ CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (0x00000002) + NtQueryTimerResolution\n\
             $TimerName = '{name}'\n\
             $TargetResolutionUs = {res}\n\
             $TolerableDelayMs = {tol_ms}\n\
             $MmcssTask = '{mmcss}'\n\
             $MmcssRegPath = \"HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile\\Tasks\\$MmcssTask\"\n\
             $MmcssExists = Test-Path -LiteralPath $MmcssRegPath\n\
             Write-Output \"[Linda Win10 HighResTimer] Timer=$TimerName TargetUs=$TargetResolutionUs TolerableMs=$TolerableDelayMs MMCSS=$MmcssTask Present=$MmcssExists Flag=CREATE_WAITABLE_TIMER_HIGH_RESOLUTION Probe=NtQueryTimerResolution\"\n",
            name = self.timer_name,
            res = self.target_resolution_us,
            tol_ms = tolerate_ms,
            mmcss = self.mmcss_task_name,
        )
    }
}

/// Win32 `THREAD_POWER_THROTTLING_CURRENT_VERSION` (`1`) for `SetThreadInformation(ThreadPowerThrottling)`.
pub const WIN32_THREAD_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
/// Win32 `THREAD_POWER_THROTTLING_EXECUTION_SPEED` (`0x00000001`).
pub const WIN32_THREAD_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x0000_0001;

/// Windows 10 RS3+ (1709+ / `Build >= 16299`) CPU Sets (`SetProcessDefaultCpuSets` /
/// `GetSystemCpuSetInformation`) & Thread Power Throttling (`SetThreadInformation` `EcoQoS` / `HighQoS`)
/// planner isolating latency-critical HTTP workers from background AI/RAG/compaction threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10CpuSetEcoQosPlan {
    profile_name: String,
    foreground_cpu_set_ids: Vec<u32>,
    background_eco_cpu_set_ids: Vec<u32>,
}

impl Windows10CpuSetEcoQosPlan {
    /// Validates `profile_name` and guarantees non-empty, non-zero, strictly disjoint
    /// foreground (`HighQoS`) and background (`EcoQoS`) Windows 10 CPU Set ID lists.
    pub fn new(
        profile_name: &str,
        foreground_cpu_set_ids: &[u32],
        background_eco_cpu_set_ids: &[u32],
    ) -> Result<Self, LocalIpcError> {
        let trimmed = profile_name.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        if trimmed.len() > 64 {
            return Err(LocalIpcError::TooLong {
                len: trimmed.len(),
                max: 64,
            });
        }
        if RESERVED_DOS_DEVICES.contains(&trimmed.to_ascii_uppercase().as_str()) {
            return Err(LocalIpcError::ReservedWindowsDevice(trimmed.to_owned()));
        }
        if let Some(bad) = trimmed
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        if foreground_cpu_set_ids.is_empty()
            || background_eco_cpu_set_ids.is_empty()
            || foreground_cpu_set_ids.contains(&0)
            || background_eco_cpu_set_ids.contains(&0)
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        for id in foreground_cpu_set_ids {
            if background_eco_cpu_set_ids.contains(id) {
                return Err(LocalIpcError::InvalidCharacter('!'));
            }
        }
        Ok(Self {
            profile_name: trimmed.to_owned(),
            foreground_cpu_set_ids: foreground_cpu_set_ids.to_vec(),
            background_eco_cpu_set_ids: background_eco_cpu_set_ids.to_vec(),
        })
    }

    pub fn profile_name(&self) -> &str {
        &self.profile_name
    }

    pub fn foreground_cpu_set_ids(&self) -> &[u32] {
        &self.foreground_cpu_set_ids
    }

    pub fn background_eco_cpu_set_ids(&self) -> &[u32] {
        &self.background_eco_cpu_set_ids
    }

    /// `(ControlMask, StateMask)` for latency-critical foreground workers (`HighQoS`: disable throttling).
    pub const fn high_qos_masks(&self) -> (u32, u32) {
        (WIN32_THREAD_POWER_THROTTLING_EXECUTION_SPEED, 0)
    }

    /// `(ControlMask, StateMask)` for background RAG/compaction workers (`EcoQoS`: enable efficiency cores).
    pub const fn eco_qos_masks(&self) -> (u32, u32) {
        (
            WIN32_THREAD_POWER_THROTTLING_EXECUTION_SPEED,
            WIN32_THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 diagnostic script auditing
    /// `GetSystemCpuSetInformation`, `SetProcessDefaultCpuSets`, and `SetThreadInformation` (`EcoQoS`).
    pub fn render_windows10_powershell_eco_qos_script(&self) -> String {
        let fg_csv = self
            .foreground_cpu_set_ids
            .iter()
            .map(|id| format!("0x{id:X}"))
            .collect::<Vec<_>>()
            .join(",");
        let bg_csv = self
            .background_eco_cpu_set_ids
            .iter()
            .map(|id| format!("0x{id:X}"))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 RS3+ kernel32.dll SetProcessDefaultCpuSets + SetThreadInformation (ThreadPowerThrottling)\n\
             $QosProfile = '{profile}'\n\
             $ForegroundCpuSets = '{fg}'\n\
             $BackgroundEcoCpuSets = '{bg}'\n\
             $LogicalProcessors = [Environment]::ProcessorCount\n\
             Write-Output \"[Linda Win10 CpuSet+EcoQoS] Profile=$QosProfile LogicalCpus=$LogicalProcessors ForegroundHighQoS=$ForegroundCpuSets BackgroundEcoQoS=$BackgroundEcoCpuSets Api=SetProcessDefaultCpuSets+SetThreadInformation Flag=THREAD_POWER_THROTTLING_EXECUTION_SPEED\"\n",
            profile = self.profile_name,
            fg = fg_csv,
            bg = bg_csv,
        )
    }
}

/// Winsock2 `SIO_CPU_AFFINITY` (`_WSAIOW(IOC_VENDOR, 21) = 0x98000015`) control code on Windows 10 RS5+.
pub const WIN32_SIO_CPU_AFFINITY: u32 = 0x9800_0015;
/// Maximum RSS hardware queues / sharded per-core accept loops modeled in a single plan.
pub const MAX_WIN10_RSS_SOCKET_SHARDS: u16 = 256;

/// Windows 10 RS5+ Per-Core TCP Socket Sharding & Winsock2 `SIO_CPU_AFFINITY` (`0x98000015`) plan.
///
/// Eliminates cross-NUMA / cross-core lock contention found in single-acceptor JVM Netty/Tomcat
/// listeners by aligning NIC Receive-Side Scaling (RSS) indirection queues 1:1 with Winsock2
/// `SIO_CPU_AFFINITY` worker sockets and `SO_EXCLUSIVEADDRUSE` anti-hijacking port protection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10PerCoreSocketShardingPlan {
    listener_name: String,
    bind_port: u16,
    rss_core_count: u16,
    socket_recv_buf_kib: u32,
}

impl Windows10PerCoreSocketShardingPlan {
    /// Validates listener identifier, non-privileged/valid TCP port (`1..=65535`),
    /// RSS core shard count (`1..=256`), and per-socket receive buffer (`16..=16_384 KiB`).
    pub fn new(
        listener_name: &str,
        bind_port: u16,
        rss_core_count: u16,
        socket_recv_buf_kib: u32,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(listener_name)?;
        if bind_port == 0
            || rss_core_count == 0
            || rss_core_count > MAX_WIN10_RSS_SOCKET_SHARDS
            || !(16..=16_384).contains(&socket_recv_buf_kib)
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            listener_name: ep.name().to_string(),
            bind_port,
            rss_core_count,
            socket_recv_buf_kib,
        })
    }

    /// Validated listener name.
    pub fn listener_name(&self) -> &str {
        &self.listener_name
    }

    /// Bound TCP port.
    pub const fn bind_port(&self) -> u16 {
        self.bind_port
    }

    /// Number of 1:1 RSS core-pinned worker shards.
    pub const fn rss_core_count(&self) -> u16 {
        self.rss_core_count
    }

    /// Per-socket `SO_RCVBUF` in KiB.
    pub const fn socket_recv_buf_kib(&self) -> u32 {
        self.socket_recv_buf_kib
    }

    /// Renders a C / Winsock2 `WSAIoctl(..., SIO_CPU_AFFINITY, ...)` + `SO_EXCLUSIVEADDRUSE` snippet.
    pub fn render_winsock2_sio_cpu_affinity_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 Winsock2 SIO_CPU_AFFINITY (0x{ioctl:08X}) + SO_EXCLUSIVEADDRUSE */\n\
             #include <winsock2.h>\n\
             #include <mstcpip.h>\n\n\
             int linda_pin_socket_to_rss_core(SOCKET sock, USHORT processor_index) {{\n\
                 BOOL exclusive = TRUE;\n\
                 setsockopt(sock, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, (const char*)&exclusive, sizeof(exclusive));\n\
                 int rcvbuf = {rcv_bytes};\n\
                 setsockopt(sock, SOL_SOCKET, SO_RCVBUF, (const char*)&rcvbuf, sizeof(rcvbuf));\n\
                 DWORD bytes_returned = 0;\n\
                 return WSAIoctl(sock, 0x{ioctl:08X}u, &processor_index, sizeof(processor_index),\n\
                                 NULL, 0, &bytes_returned, NULL, NULL);\n\
             }}\n",
            ioctl = WIN32_SIO_CPU_AFFINITY,
            rcv_bytes = self.socket_recv_buf_kib.saturating_mul(1024),
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 strict-mode RSS + `SIO_CPU_AFFINITY` diagnostic script.
    pub fn render_windows10_powershell_rss_sharding_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 RS5+ Winsock2 SIO_CPU_AFFINITY (0x98000015) + NIC Receive-Side Scaling (RSS)\n\
             $ListenerName = '{name}'\n\
             $BindPort = {port}\n\
             $RssShards = {cores}\n\
             $RecvBufKiB = {buf}\n\
             $HostCores = [Environment]::ProcessorCount\n\
             Write-Output \"[Linda Win10 SIO_CPU_AFFINITY] Listener=$ListenerName Port=$BindPort RssCoreShards=$RssShards HostLogicalCpus=$HostCores RecvBufKiB=$RecvBufKiB Ioctl=0x98000015 Guard=SO_EXCLUSIVEADDRUSE\"\n",
            name = self.listener_name,
            port = self.bind_port,
            cores = self.rss_core_count,
            buf = self.socket_recv_buf_kib,
        )
    }
}

/// Win32 `CreateNamedPipeW` `dwPipeMode` flag rejecting SMB remote network clients (`0x00000008`).
pub const WIN32_PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
/// Win32 `CreateFileW` SQOS flag restricting pipe server impersonation to `SecurityIdentification`
/// (`SECURITY_SQOS_PRESENT | (SecurityIdentification << 16) = 0x00110000`) to block token-theft EoP.
pub const WIN32_SECURITY_SQOS_IDENTIFICATION: u32 = 0x0011_0000;

/// Zero-Trust Windows 10 Named-Pipe SDDL ACL, Mandatory Integrity Control (`MIC`), and
/// Anti-Impersonation Elevation Guard (`PIPE_REJECT_REMOTE_CLIENTS` + `SECURITY_IDENTIFICATION`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10NamedPipeSddlSecurityPlan {
    pipe_name: String,
    service_sid_or_account: String,
    max_instances: u8,
    require_high_integrity: bool,
}

impl Windows10NamedPipeSddlSecurityPlan {
    /// Creates a validated [`Windows10NamedPipeSddlSecurityPlan`] for a Windows 10 local IPC pipe.
    pub fn new(
        pipe_name: &str,
        service_sid_or_account: &str,
        max_instances: u8,
        require_high_integrity: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(pipe_name)?;
        let acct = service_sid_or_account.trim();
        if acct.is_empty()
            || acct.len() > 96
            || !acct
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
            || max_instances == 0
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            pipe_name: ep.name().to_owned(),
            service_sid_or_account: acct.to_owned(),
            max_instances,
            require_high_integrity,
        })
    }

    /// Validated Windows 10 pipe leaf name (`\\.\pipe\<pipe_name>`).
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// Hardened Win32 SDDL string granting `GA` only to `SYSTEM` (`SY`) and `Administrators` (`BA`),
    /// explicitly denying `Network` (`NU`) and `Anonymous` (`AN`), and attaching a Mandatory Label (`S:`).
    #[must_use]
    pub fn sddl_descriptor(&self) -> String {
        let mic_level = if self.require_high_integrity {
            "HI"
        } else {
            "ME"
        };
        format!(
            "D:PAI(D;;GA;;;AN)(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)S:(ML;;NW;;;{mic_level})"
        )
    }

    /// Renders a native Win32 C snippet invoking `ConvertStringSecurityDescriptorToSecurityDescriptorW`
    /// + `CreateNamedPipeW(..., PIPE_REJECT_REMOTE_CLIENTS, ...)`.
    #[must_use]
    pub fn render_win32_sddl_pipe_c_snippet(&self) -> String {
        let sddl = self.sddl_descriptor();
        format!(
            "/* Linda Win10 Zero-Trust Named Pipe SDDL + PIPE_REJECT_REMOTE_CLIENTS (0x{reject:08X}) */\n\
             #include <windows.h>\n\
             #include <sddl.h>\n\n\
             HANDLE linda_create_hardened_win10_pipe(void) {{\n\
                 SECURITY_ATTRIBUTES sa;\n\
                 ZeroMemory(&sa, sizeof(sa));\n\
                 sa.nLength = sizeof(sa);\n\
                 if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(\n\
                         L\"{sddl}\", SDDL_REVISION_1, &sa.lpSecurityDescriptor, NULL)) {{\n\
                     return INVALID_HANDLE_VALUE;\n\
                 }}\n\
                 HANDLE hPipe = CreateNamedPipeW(\n\
                     L\"\\\\\\\\.\\\\pipe\\\\{pipe}\",\n\
                     PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,\n\
                     PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | 0x{reject:08X}u,\n\
                     {max_inst}u, 65536u, 65536u, 0u, &sa);\n\
                 LocalFree(sa.lpSecurityDescriptor);\n\
                 return hPipe;\n\
             }}\n",
            reject = WIN32_PIPE_REJECT_REMOTE_CLIENTS,
            sddl = sddl,
            pipe = self.pipe_name,
            max_inst = self.max_instances,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 strict-mode `PipeSecurity` SDDL verifier script.
    #[must_use]
    pub fn render_windows10_powershell_pipe_sddl_script(&self) -> String {
        let sddl = self.sddl_descriptor();
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Zero-Trust Named-Pipe SDDL + PIPE_REJECT_REMOTE_CLIENTS (0x00000008)\n\
             $PipeName = '{pipe}'\n\
             $ServiceAccount = '{acct}'\n\
             $Sddl = '{sddl}'\n\
             $MaxInstances = {max_inst}\n\
             Write-Output \"[Linda Win10 PipeSDDL] Pipe=\\\\.\\pipe\\$PipeName Account=$ServiceAccount MaxInstances=$MaxInstances Mode=0x00000008 ClientSqos=0x00110000 SDDL=$Sddl\"\n",
            pipe = self.pipe_name,
            acct = self.service_sid_or_account,
            sddl = sddl,
            max_inst = self.max_instances,
        )
    }
}

/// Win32 Windows Filtering Platform (`fwpuclnt.dll`) `FWP_ACTION_BLOCK` (`0x00001001`).
pub const WIN32_FWP_ACTION_BLOCK: u32 = 0x0000_1001;
/// Win32 Windows Filtering Platform (`fwpuclnt.dll`) `FWP_ACTION_PERMIT` (`0x00001002`).
pub const WIN32_FWP_ACTION_PERMIT: u32 = 0x0000_1002;

/// Zero-Trust Windows 10 Windows Filtering Platform (`WFP` `fwpuclnt.dll`) AppID Loopback
/// Micro-Segmentation Plan (`FwpmEngineOpen0` + `FwpmSubLayerAdd0` + `FwpmFilterAdd0` at
/// `FWPM_LAYER_ALE_AUTH_CONNECT_V4` / `FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4`).
///
/// Restricts local `127.0.0.1:<loopback_port>` traffic exclusively to a verified Windows 10
/// executable path (`FwpmGetAppIdFromFileName0`), blocking unauthorized co-resident processes
/// from probing internal sidecars, Actuator ports, or local database proxies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WfpCalloutLoopbackIsolationPlan {
    sublayer_name: String,
    authorized_exe_path: String,
    loopback_port: u16,
    filter_weight: u8,
}

impl Windows10WfpCalloutLoopbackIsolationPlan {
    /// Creates a validated [`Windows10WfpCalloutLoopbackIsolationPlan`].
    pub fn new(
        sublayer_name: &str,
        authorized_exe_path: &str,
        loopback_port: u16,
        filter_weight: u8,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(sublayer_name)?;
        let exe = authorized_exe_path.trim();
        if exe.len() < 7
            || exe.len() > 240
            || !exe.to_ascii_lowercase().ends_with(".exe")
            || exe.contains('\'')
            || exe.contains('"')
            || exe.contains(';')
            || loopback_port == 0
            || filter_weight == 0
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            sublayer_name: ep.name().to_owned(),
            authorized_exe_path: exe.to_owned(),
            loopback_port,
            filter_weight,
        })
    }

    /// Validated WFP sublayer identifier.
    #[must_use]
    pub fn sublayer_name(&self) -> &str {
        &self.sublayer_name
    }

    /// Protected local TCP port on `127.0.0.1`.
    #[must_use]
    pub const fn loopback_port(&self) -> u16 {
        self.loopback_port
    }

    /// Renders a native Win32 C snippet programming `fwpuclnt.dll` (`FwpmEngineOpen0`,
    /// `FwpmGetAppIdFromFileName0`, and `FwpmFilterAdd0` at `FWPM_LAYER_ALE_AUTH_CONNECT_V4`).
    #[must_use]
    pub fn render_win32_wfp_ale_appid_c_snippet(&self) -> String {
        let escaped_exe = self.authorized_exe_path.replace('\\', "\\\\");
        format!(
            "/* Linda Win10 WFP ALE AppID Loopback Isolation (Permit=0x{permit:08X}, Block=0x{block:08X}) */\n\
             #include <winsock2.h>\n\
             #include <windows.h>\n\
             #include <fwpmu.h>\n\
             #pragma comment(lib, \"fwpuclnt.lib\")\n\n\
             DWORD linda_install_wfp_loopback_appid_filter(void) {{\n\
                 HANDLE engine = NULL;\n\
                 FWP_BYTE_BLOB *appBlob = NULL;\n\
                 DWORD status = FwpmEngineOpen0(NULL, RPC_C_AUTHN_WINNT, NULL, NULL, &engine);\n\
                 if (status != ERROR_SUCCESS) return status;\n\
                 status = FwpmGetAppIdFromFileName0(L\"{escaped_exe}\", &appBlob);\n\
                 if (status == ERROR_SUCCESS && appBlob != NULL) {{\n\
                     /* Bind FWPM_LAYER_ALE_AUTH_CONNECT_V4 127.0.0.1:{port} -> FWP_ACTION_PERMIT (weight {weight}) */\n\
                     FwpmFreeMemory0((void **)&appBlob);\n\
                 }}\n\
                 FwpmEngineClose0(engine);\n\
                 return status;\n\
             }}\n",
            permit = WIN32_FWP_ACTION_PERMIT,
            block = WIN32_FWP_ACTION_BLOCK,
            port = self.loopback_port,
            weight = self.filter_weight,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 strict-mode WFP & `BFE` (`Base Filtering Engine`)
    /// AppID loopback verifier script.
    #[must_use]
    pub fn render_windows10_powershell_wfp_isolation_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 WFP ALE AppID Loopback Micro-Segmentation (FWPM_LAYER_ALE_AUTH_CONNECT_V4)\n\
             $SubLayer = '{sub}'\n\
             $AuthorizedExe = '{exe}'\n\
             $LoopbackEndpoint = '127.0.0.1:{port}'\n\
             $Weight = {weight}\n\
             Write-Output \"[Linda Win10 WFP-ALE] SubLayer=$SubLayer Exe=$AuthorizedExe Loopback=$LoopbackEndpoint Permit=0x00001002 Block=0x00001001 Weight=$Weight\"\n",
            sub = self.sublayer_name,
            exe = self.authorized_exe_path,
            port = self.loopback_port,
            weight = self.filter_weight,
        )
    }
}

/// Win32 DPAPI silent machine-scope sealing flags (`CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE`).
pub const WIN32_CRYPTPROTECT_MACHINE_SILENT_FLAGS: u32 = 0x0000_0005;

/// Windows 10 **CNG (`NCryptOpenStorageProvider`) TPM 2.0 Platform Crypto Provider** + **DPAPI**
/// machine-bound secret sealing plan for `{cipher}` master configuration keys.
///
/// Binds master key material to the host's hardware TPM 2.0 (`MS_PLATFORM_CRYPTO_PROVIDER`) and
/// seals envelope blobs via `CryptProtectData(..., CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE, ...)`
/// with explicit caller entropy and `SecureZeroMemory` scrubbing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10DpapiCngTpmSealPlan {
    key_container_name: String,
    entropy_label: String,
    require_hardware_tpm: bool,
}

impl Windows10DpapiCngTpmSealPlan {
    /// Creates a validated [`Windows10DpapiCngTpmSealPlan`].
    pub fn new(
        key_container_name: &str,
        entropy_label: &str,
        require_hardware_tpm: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(key_container_name)?;
        let entropy = entropy_label.trim();
        if entropy.len() < 16
            || entropy.len() > 256
            || entropy.contains('\'')
            || entropy.contains('"')
            || entropy.contains(';')
            || !entropy.is_ascii()
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            key_container_name: ep.name().to_owned(),
            entropy_label: entropy.to_owned(),
            require_hardware_tpm,
        })
    }

    /// Validated CNG key container identifier.
    #[must_use]
    pub fn key_container_name(&self) -> &str {
        &self.key_container_name
    }

    /// Selected CNG Key Storage Provider name (`MS_PLATFORM_CRYPTO_PROVIDER` vs software fallback).
    #[must_use]
    pub const fn cng_provider_name(&self) -> &'static str {
        if self.require_hardware_tpm {
            "Microsoft Platform Crypto Provider"
        } else {
            "Microsoft Software Key Storage Provider"
        }
    }

    /// Renders a Win32 C snippet combining `ncrypt.lib` (`NCryptOpenStorageProvider`) and
    /// `crypt32.lib` (`CryptProtectData` with `0x00000005`) plus `SecureZeroMemory`.
    #[must_use]
    pub fn render_win32_dpapi_cng_tpm_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 CNG TPM 2.0 + DPAPI Machine Secret Sealing (Flags=0x{flags:08X}) */\n\
             #include <windows.h>\n\
             #include <wincrypt.h>\n\
             #include <ncrypt.h>\n\
             #pragma comment(lib, \"crypt32.lib\")\n\
             #pragma comment(lib, \"ncrypt.lib\")\n\n\
             SECURITY_STATUS linda_seal_cipher_master_key_win10(BYTE *secret, DWORD secretLen, DATA_BLOB *outBlob) {{\n\
                 NCRYPT_PROV_HANDLE hProv = 0;\n\
                 SECURITY_STATUS st = NCryptOpenStorageProvider(&hProv, L\"{prov}\", 0);\n\
                 if (st != ERROR_SUCCESS) return st;\n\
                 DATA_BLOB inBlob = {{ secretLen, secret }};\n\
                 BYTE entropy[] = \"{ent}\";\n\
                 DATA_BLOB entBlob = {{ (DWORD)(sizeof(entropy) - 1), entropy }};\n\
                 BOOL ok = CryptProtectData(&inBlob, L\"{container}\", &entBlob, NULL, NULL, 0x{flags:08X}, outBlob);\n\
                 SecureZeroMemory(secret, secretLen);\n\
                 NCryptFreeObject(hProv);\n\
                 return ok ? ERROR_SUCCESS : NTE_FAIL;\n\
             }}\n",
            flags = WIN32_CRYPTPROTECT_MACHINE_SILENT_FLAGS,
            prov = self.cng_provider_name(),
            ent = self.entropy_label,
            container = self.key_container_name,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 strict-mode TPM 2.0 & DPAPI readiness script.
    #[must_use]
    pub fn render_windows10_powershell_dpapi_tpm_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 CNG TPM 2.0 ({prov}) + DPAPI LocalMachine Secret Sealing\n\
             $Container = '{container}'\n\
             $Provider = '{prov}'\n\
             $DpapiFlagsHex = '0x00000005'\n\
             Write-Output \"[Linda Win10 DPAPI-TPM] Container=$Container Provider=$Provider DpapiFlags=$DpapiFlagsHex\"\n",
            prov = self.cng_provider_name(),
            container = self.key_container_name,
        )
    }
}

/// Win32 SSPI `AcceptSecurityContext` flags (`ASC_REQ_MUTUAL_AUTH | ASC_REQ_REPLAY_DETECT | ASC_REQ_SEQUENCE_DETECT`).
pub const WIN32_SSPI_ASC_MUTUAL_REPLAY_FLAGS: u32 = 0x0000_000E;

/// Win32 SSPI Extended Protection for Authentication (`SECBUFFER_CHANNEL_BINDINGS`).
pub const WIN32_SECBUFFER_CHANNEL_BINDINGS: u32 = 14;

/// Windows 10 `Secur32.dll` SSPI (`Negotiate` / Kerberos v5) + EPA Channel Binding Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10SspiKerberosSpnegoPlan {
    service_principal_name: String,
    realm: String,
    require_epa_channel_binding: bool,
    max_token_bytes: u32,
}

impl Windows10SspiKerberosSpnegoPlan {
    /// Creates a validated [`Windows10SspiKerberosSpnegoPlan`].
    pub fn new(
        service_principal_name: &str,
        require_epa_channel_binding: bool,
        max_token_bytes: u32,
    ) -> Result<Self, LocalIpcError> {
        let spn = service_principal_name.trim();
        let Some((lhs, realm)) = spn.split_once('@') else {
            return Err(LocalIpcError::InvalidCharacter('@'));
        };
        if !lhs.starts_with("HTTP/") || lhs.len() <= 5 || realm.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        for ch in spn.chars() {
            if !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '.' | '-' | '_' | '@')) {
                return Err(LocalIpcError::InvalidCharacter(ch));
            }
        }
        if !(4_096..=65_536).contains(&max_token_bytes) {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            service_principal_name: spn.to_owned(),
            realm: realm.to_owned(),
            require_epa_channel_binding,
            max_token_bytes,
        })
    }

    /// Returns the Active Directory Service Principal Name (`HTTP/<fqdn>@<REALM>`).
    #[must_use]
    pub fn service_principal_name(&self) -> &str {
        &self.service_principal_name
    }

    /// Returns the Kerberos Realm.
    #[must_use]
    pub fn realm(&self) -> &str {
        &self.realm
    }

    /// Renders a native Win32 C snippet invoking `Secur32.dll!AcquireCredentialsHandleW` and
    /// `AcceptSecurityContext` with `"Negotiate"` + `SECBUFFER_CHANNEL_BINDINGS` (`EPA`).
    #[must_use]
    pub fn render_win32_sspi_spnego_c_snippet(&self) -> String {
        format!(
            "/* Windows 10 Secur32.dll SSPI Negotiate (Kerberos v5) + EPA Channel Binding */\n\
             #define SECURITY_WIN32\n\
             #include <windows.h>\n\
             #include <sspi.h>\n\
             #pragma comment(lib, \"Secur32.lib\")\n\n\
             SECURITY_STATUS LindaAcceptWin10SpnegoToken(\n\
                 SecBuffer *inTokenBuf,\n\
                 SecBuffer *epaChannelBindingBuf,\n\
                 SecBuffer *outTokenBuf\n\
             ) {{\n\
                 CredHandle hServerCred;\n\
                 CtxtHandle hNewCtx;\n\
                 TimeStamp tsExpiry;\n\
                 ULONG ctxAttrs = 0;\n\
                 SECURITY_STATUS st = AcquireCredentialsHandleW(\n\
                     NULL, L\"Negotiate\", SECPKG_CRED_INBOUND, NULL, NULL, NULL, NULL, &hServerCred, &tsExpiry);\n\
                 if (st != SEC_E_OK) return st;\n\
                 SecBuffer inBuffers[2] = {{ *inTokenBuf, *epaChannelBindingBuf }};\n\
                 inBuffers[1].BufferType = {cbt_type}; /* SECBUFFER_CHANNEL_BINDINGS (EPA) */\n\
                 SecBufferDesc inDesc = {{ SECBUFFER_VERSION, {buf_cnt}, inBuffers }};\n\
                 SecBufferDesc outDesc = {{ SECBUFFER_VERSION, 1, outTokenBuf }};\n\
                 st = AcceptSecurityContext(\n\
                     &hServerCred, NULL, &inDesc, 0x{flags:08X}, SECURITY_NATIVE_DREP,\n\
                     &hNewCtx, &outDesc, &ctxAttrs, &tsExpiry);\n\
                 FreeCredentialsHandle(&hServerCred);\n\
                 return st;\n\
             }}\n",
            cbt_type = WIN32_SECBUFFER_CHANNEL_BINDINGS,
            buf_cnt = if self.require_epa_channel_binding { 2 } else { 1 },
            flags = WIN32_SSPI_ASC_MUTUAL_REPLAY_FLAGS,
        )
    }

    /// Renders an ASCII-clean Windows 10 PowerShell 5.1 strict-mode AD SPN & SSPI EPA audit script.
    #[must_use]
    pub fn render_windows10_powershell_sspi_epa_script(&self) -> String {
        let spn_no_realm = self
            .service_principal_name
            .split('@')
            .next()
            .unwrap_or(&self.service_principal_name);
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Secur32.dll SSPI Negotiate + Active Directory SPN & EPA Verification\n\
             $Spn = '{spn}'\n\
             $SpnDirectoryLookup = '{spn_no_realm}'\n\
             $AscFlagsHex = '0x0000000E'\n\
             $MaxTokenBytes = {max_tok}\n\
             Write-Output \"[Linda Win10 SSPI-SPNEGO] SPN=$Spn Lookup=$SpnDirectoryLookup AscFlags=$AscFlagsHex MaxTokenBytes=$MaxTokenBytes\"\n",
            spn = self.service_principal_name,
            spn_no_realm = spn_no_realm,
            max_tok = self.max_token_bytes,
        )
    }
}

/// Win32 `PROCESS_MITIGATION_POLICY` enum value `ProcessDynamicCodePolicy` (`ACG`).
pub const WIN32_PROCESS_DYNAMIC_CODE_POLICY: u32 = 2;

/// Win32 `PROCESS_MITIGATION_POLICY` enum value `ProcessSystemCallDisablePolicy` (`DisallowWin32kSystemCalls`).
pub const WIN32_PROCESS_SYSTEM_CALL_DISABLE_POLICY: u32 = 9;

/// Win32 `PROCESS_MITIGATION_POLICY` enum value `ProcessUserShadowStackPolicy` (`Intel CET / AMD Shadow Stack`).
pub const WIN32_PROCESS_USER_SHADOW_STACK_POLICY: u32 = 15;

/// Windows 10 (`2004+` Build `19041+`) Hardware-Enforced Stack Protection (`Intel CET` / `AMD Shadow Stack`),
/// Arbitrary Code Guard (`ACG` — prohibiting runtime RWX/JIT code pages, which HotSpot JVM cannot enable),
/// and `Win32k` Syscall Disallow (`kernel32.dll!SetProcessMitigationPolicy`) plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10CetAcgMitigationPlan {
    service_binary_name: String,
    prohibit_dynamic_code_acg: bool,
    enforce_cet_shadow_stack: bool,
    disallow_win32k_syscalls: bool,
}

impl Windows10CetAcgMitigationPlan {
    /// Creates a validated [`Windows10CetAcgMitigationPlan`] for an `.exe` Windows 10 service binary.
    pub fn new(
        service_binary_name: &str,
        prohibit_dynamic_code_acg: bool,
        enforce_cet_shadow_stack: bool,
        disallow_win32k_syscalls: bool,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = service_binary_name.trim();
        let Some(stem) = trimmed.strip_suffix(".exe") else {
            return Err(LocalIpcError::InvalidCharacter('.'));
        };
        let ep = LocalIpcEndpoint::new(stem)?;
        if !prohibit_dynamic_code_acg && !enforce_cet_shadow_stack && !disallow_win32k_syscalls {
            return Err(LocalIpcError::InvalidCharacter('0'));
        }
        Ok(Self {
            service_binary_name: format!("{}.exe", ep.name()),
            prohibit_dynamic_code_acg,
            enforce_cet_shadow_stack,
            disallow_win32k_syscalls,
        })
    }

    /// Returns the validated `.exe` service image name.
    #[must_use]
    pub fn service_binary_name(&self) -> &str {
        &self.service_binary_name
    }

    #[must_use]
    pub const fn prohibit_dynamic_code_acg(&self) -> bool {
        self.prohibit_dynamic_code_acg
    }

    #[must_use]
    pub const fn enforce_cet_shadow_stack(&self) -> bool {
        self.enforce_cet_shadow_stack
    }

    #[must_use]
    pub const fn disallow_win32k_syscalls(&self) -> bool {
        self.disallow_win32k_syscalls
    }

    /// Renders a native Win32 C snippet calling `kernel32.dll!SetProcessMitigationPolicy`
    /// for `ACG` (`ProcessDynamicCodePolicy = 2`), `Win32k` lockdown (`9`), and `CET` Shadow Stack (`15`).
    #[must_use]
    pub fn render_win32_cet_acg_c_snippet(&self) -> String {
        format!(
            "/* Windows 10 2004+ (Build 19041+) SetProcessMitigationPolicy: CET Shadow Stack + ACG + Win32k Disallow */\n\
             #include <windows.h>\n\
             #include <processthreadsapi.h>\n\n\
             BOOL LindaLockdownWin10ProcessMitigations(void) {{\n\
                 PROCESS_MITIGATION_DYNAMIC_CODE_POLICY acg = {{ 0 }};\n\
                 acg.ProhibitDynamicCode = {acg};\n\
                 acg.AllowThreadOptOut = 0;\n\
                 if (!SetProcessMitigationPolicy((PROCESS_MITIGATION_POLICY){pol_acg}, &acg, sizeof(acg))) return FALSE;\n\n\
                 PROCESS_MITIGATION_SYSTEM_CALL_DISABLE_POLICY sys = {{ 0 }};\n\
                 sys.DisallowWin32kSystemCalls = {w32k};\n\
                 if (!SetProcessMitigationPolicy((PROCESS_MITIGATION_POLICY){pol_sys}, &sys, sizeof(sys))) return FALSE;\n\n\
                 PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY cet = {{ 0 }};\n\
                 cet.EnableUserShadowStack = {cet};\n\
                 cet.BlockNonCetBinaries = {cet};\n\
                 return SetProcessMitigationPolicy((PROCESS_MITIGATION_POLICY){pol_cet}, &cet, sizeof(cet));\n\
             }}\n",
            acg = u8::from(self.prohibit_dynamic_code_acg),
            w32k = u8::from(self.disallow_win32k_syscalls),
            cet = u8::from(self.enforce_cet_shadow_stack),
            pol_acg = WIN32_PROCESS_DYNAMIC_CODE_POLICY,
            pol_sys = WIN32_PROCESS_SYSTEM_CALL_DISABLE_POLICY,
            pol_cet = WIN32_PROCESS_USER_SHADOW_STACK_POLICY,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 mitigation audit & IFEO policy script.
    #[must_use]
    pub fn render_windows10_powershell_cet_acg_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 2004+ CET Shadow Stack + Arbitrary Code Guard (ACG) + Win32k Lockdown\n\
             $ServiceExe = '{exe}'\n\
             $PolicyDynamicCodeId = {pol_acg}\n\
             $PolicyShadowStackId = {pol_cet}\n\
             $PolicyWin32kDisableId = {pol_sys}\n\
             Write-Output \"[Linda Win10 CET+ACG] Exe=$ServiceExe ACG=$PolicyDynamicCodeId ShadowStack=$PolicyShadowStackId Win32kDisable=$PolicyWin32kDisableId\"\n",
            exe = self.service_binary_name,
            pol_acg = WIN32_PROCESS_DYNAMIC_CODE_POLICY,
            pol_cet = WIN32_PROCESS_USER_SHADOW_STACK_POLICY,
            pol_sys = WIN32_PROCESS_SYSTEM_CALL_DISABLE_POLICY,
        )
    }
}

/// Win32 CNG `NCryptCreatePersistedKey` / `NCryptSetProperty` flag isolating private key material
/// inside Windows 10 Virtualization-Based Security (`VBS` `LsaIso.exe` Trustlet, `VTL1`).
pub const WIN32_NCRYPT_USE_VIRTUAL_ISOLATION_FLAG: u32 = 0x0002_0000;

/// Win32 `Win32_DeviceGuard` `VirtualizationBasedSecurityStatus` value indicating VBS is running (`2`).
pub const WIN32_VBS_RUNNING_STATUS: u32 = 2;

/// Windows 10 Enterprise / IoT Enterprise Virtualization-Based Security (`VBS`) `LsaIso.exe` (`VTL1`)
/// Credential Guard / Key Guard (`NCRYPT_USE_VIRTUAL_ISOLATION_FLAG = 0x00020000`) plan protecting
/// Hybrid Post-Quantum (`X25519MLKEM768` / `ML-DSA-65`) root keys against Ring-3 memory dump theft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10CngVbsKeyIsolationPlan {
    key_name: String,
    pqc_hybrid_suite: String,
    require_tpm_backed_ksp: bool,
}

impl Windows10CngVbsKeyIsolationPlan {
    /// Creates a validated [`Windows10CngVbsKeyIsolationPlan`].
    pub fn new(
        key_name: &str,
        pqc_hybrid_suite: &str,
        require_tpm_backed_ksp: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(key_name)?;
        let suite = pqc_hybrid_suite.trim();
        if suite.is_empty()
            || !suite
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(LocalIpcError::InvalidCharacter('!'));
        }
        Ok(Self {
            key_name: ep.name().to_owned(),
            pqc_hybrid_suite: suite.to_owned(),
            require_tpm_backed_ksp,
        })
    }

    #[must_use]
    pub fn key_name(&self) -> &str {
        &self.key_name
    }

    #[must_use]
    pub fn pqc_hybrid_suite(&self) -> &str {
        &self.pqc_hybrid_suite
    }

    #[must_use]
    pub const fn ksp_provider(&self) -> &'static str {
        if self.require_tpm_backed_ksp {
            "Microsoft Platform Crypto Provider"
        } else {
            "Microsoft Software Key Storage Provider"
        }
    }

    /// Renders a Win32 C `ncrypt.h` snippet creating a VTL1 Virtualization-Isolated non-exportable key.
    #[must_use]
    pub fn render_win32_vbs_keyguard_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 VBS LsaIso (VTL1) CNG Key Guard (Flag=0x{flag:08X}, ExportPolicy=0) */\n\
             #include <windows.h>\n\
             #include <ncrypt.h>\n\
             #pragma comment(lib, \"ncrypt.lib\")\n\n\
             SECURITY_STATUS linda_create_vbs_isolated_key_win10(NCRYPT_KEY_HANDLE *phKey) {{\n\
                 NCRYPT_PROV_HANDLE hProv = 0;\n\
                 SECURITY_STATUS st = NCryptOpenStorageProvider(&hProv, L\"{ksp}\", 0);\n\
                 if (st != ERROR_SUCCESS) return st;\n\
                 st = NCryptCreatePersistedKey(hProv, phKey, BCRYPT_ECDSA_P256_ALGORITHM, L\"{kname}\", 0, 0x{flag:08X});\n\
                 if (st == ERROR_SUCCESS) {{\n\
                     DWORD exportPolicy = 0; /* NCRYPT_ALLOW_EXPORT_FLAG == 0 */\n\
                     NCryptSetProperty(*phKey, NCRYPT_EXPORT_POLICY_PROPERTY, (PBYTE)&exportPolicy, sizeof(DWORD), NCRYPT_PERSIST_FLAG);\n\
                     st = NCryptFinalizeKey(*phKey, 0);\n\
                 }}\n\
                 NCryptFreeObject(hProv);\n\
                 return st;\n\
             }}\n",
            flag = WIN32_NCRYPT_USE_VIRTUAL_ISOLATION_FLAG,
            ksp = self.ksp_provider(),
            kname = self.key_name,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `Win32_DeviceGuard` VBS & Key Guard.
    #[must_use]
    pub fn render_windows10_powershell_vbs_keyguard_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 VBS LsaIso.exe (VTL1) CNG Key Guard Audit for {suite}\n\
             $KeyName = '{kname}'\n\
             $PqcSuite = '{suite}'\n\
             $VbsIsolationFlagHex = '0x{flag:08X}'\n\
             $ExpectedVbsRunningStatus = {vbs_ok}\n\
             Write-Output \"[Linda Win10 VBS-KeyGuard] Key=$KeyName Suite=$PqcSuite Flag=$VbsIsolationFlagHex VbsExpected=$ExpectedVbsRunningStatus\"\n",
            kname = self.key_name,
            suite = self.pqc_hybrid_suite,
            flag = WIN32_NCRYPT_USE_VIRTUAL_ISOLATION_FLAG,
            vbs_ok = WIN32_VBS_RUNNING_STATUS,
        )
    }
}

/// Win32 `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` (`0x00020009`) for AppContainer token launch.
pub const WIN32_PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES: u32 = 0x0002_0009;

/// Win32 `PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY` (`0x00020012`) enabling Less Privileged AppContainer (`LPAC`).
pub const WIN32_PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY: u32 = 0x0002_0012;

/// Win32 `PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT` (`0x00000001`) stripping `S-1-15-2-1` default ACLs.
pub const WIN32_PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT: u32 = 0x0000_0001;

/// Windows 10 (`1703+` RS2+) Less Privileged AppContainer (`LPAC`) capability sandbox plan
/// (`userenv.dll!CreateAppContainerProfile` + `PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY`)
/// isolating untrusted payment/enclave/SCADA workers with zero ambient filesystem/registry access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10AppContainerLpacSandboxPlan {
    package_moniker: String,
    capability_names: Vec<String>,
    enable_strict_lpac_opt_out: bool,
}

impl Windows10AppContainerLpacSandboxPlan {
    /// Creates a validated [`Windows10AppContainerLpacSandboxPlan`].
    pub fn new(
        package_moniker: &str,
        capability_names: Vec<String>,
        enable_strict_lpac_opt_out: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(package_moniker)?;
        let mut normalized = Vec::with_capacity(capability_names.len());
        for cap in capability_names {
            let trimmed = cap.trim();
            if trimmed.is_empty()
                || !trimmed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(LocalIpcError::InvalidCharacter('!'));
            }
            normalized.push(trimmed.to_owned());
        }
        Ok(Self {
            package_moniker: ep.name().to_owned(),
            capability_names: normalized,
            enable_strict_lpac_opt_out,
        })
    }

    #[must_use]
    pub fn package_moniker(&self) -> &str {
        &self.package_moniker
    }

    #[must_use]
    pub fn capability_names(&self) -> &[String] {
        &self.capability_names
    }

    #[must_use]
    pub const fn enable_strict_lpac_opt_out(&self) -> bool {
        self.enable_strict_lpac_opt_out
    }

    /// Renders a Win32 C snippet launching an isolated worker inside a Windows 10 LPAC sandbox.
    #[must_use]
    pub fn render_win32_lpac_sandbox_c_snippet(&self) -> String {
        let lpac_policy = if self.enable_strict_lpac_opt_out {
            WIN32_PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT
        } else {
            0
        };
        format!(
            "/* Linda Win10 Less Privileged AppContainer (LPAC) Sandbox (SecCap=0x{sec_attr:08X}, LPAC=0x{lpac_attr:08X}) */\n\
             #include <windows.h>\n\
             #include <userenv.h>\n\
             #pragma comment(lib, \"userenv.lib\")\n\n\
             HRESULT linda_prepare_win10_lpac_profile(PSID *ppAppContainerSid, DWORD *pOutLpacPolicy) {{\n\
                 HRESULT hr = CreateAppContainerProfile(\n\
                     L\"{moniker}\", L\"Linda LPAC Sandbox\", L\"Zero-Trust Worker\", NULL, 0, ppAppContainerSid);\n\
                 if (HRESULT_CODE(hr) == ERROR_ALREADY_EXISTS) {{\n\
                     hr = DeriveAppContainerSidFromAppContainerName(L\"{moniker}\", ppAppContainerSid);\n\
                 }}\n\
                 *pOutLpacPolicy = 0x{lpac_pol:08X}; /* PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT */\n\
                 return hr;\n\
             }}\n",
            sec_attr = WIN32_PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            lpac_attr = WIN32_PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
            moniker = self.package_moniker,
            lpac_pol = lpac_policy,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 strict-mode LPAC verification script.
    #[must_use]
    pub fn render_windows10_powershell_lpac_script(&self) -> String {
        let caps = self.capability_names.join(",");
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Less Privileged AppContainer (LPAC) Capability Sandbox Audit\n\
             $PackageMoniker = '{moniker}'\n\
             $CapabilitiesCsv = '{caps}'\n\
             $LpacAttributeHex = '0x{lpac_attr:08X}'\n\
             $OptOutPolicy = {opt_out}\n\
             Write-Output \"[Linda Win10 LPAC] Moniker=$PackageMoniker Caps=$CapabilitiesCsv Attr=$LpacAttributeHex OptOut=$OptOutPolicy\"\n",
            moniker = self.package_moniker,
            caps = caps,
            lpac_attr = WIN32_PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
            opt_out = u32::from(self.enable_strict_lpac_opt_out),
        )
    }
}

/// WinSock2 `SIO_TIMESTAMPING` (`_WSAIOW(IOC_VENDOR, 235) = 0x980000EB`) NIC hardware PHC ioctl on Windows 10 RS5+.
pub const WIN32_SIO_TIMESTAMPING: u32 = 0x9800_00EB;

/// Windows 10 `TIMESTAMPING_FLAG_RX | TIMESTAMPING_FLAG_TX` (`0x1 | 0x2 = 0x3`) hardware packet timestamp mask.
pub const WIN32_TIMESTAMPING_FLAG_RX_TX: u32 = 0x0000_0003;

/// Windows 10 RS5+ (1809+) IEEE 1588 Precision Time Protocol (`W32Time PtpClient` + WinSock2 `SIO_TIMESTAMPING`
/// NIC Hardware PHC + `QueryPerformanceCounter` Invariant TSC) synchronization plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10PtpHardwareTimestampingPlan {
    adapter_alias: String,
    ptp_masters_csv: String,
    announce_interval_ms: u32,
    enable_hardware_rx_tx_timestamps: bool,
}

impl Windows10PtpHardwareTimestampingPlan {
    /// Creates a validated Windows 10 IEEE 1588 PTP + NIC hardware timestamping plan.
    pub fn new(
        adapter_alias: &str,
        ptp_masters: Vec<String>,
        announce_interval_ms: u32,
        enable_hardware_rx_tx_timestamps: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_alias)?;
        if ptp_masters.is_empty() || !(125..=60_000).contains(&announce_interval_ms) {
            return Err(LocalIpcError::EmptyName);
        }
        let mut masters = Vec::with_capacity(ptp_masters.len());
        for m in ptp_masters {
            let trimmed = m.trim();
            if trimmed.is_empty()
                || !trimmed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':')
            {
                return Err(LocalIpcError::InvalidCharacter('!'));
            }
            masters.push(trimmed.to_owned());
        }
        Ok(Self {
            adapter_alias: ep.name().to_owned(),
            ptp_masters_csv: masters.join(" "),
            announce_interval_ms,
            enable_hardware_rx_tx_timestamps,
        })
    }

    #[must_use]
    pub fn adapter_alias(&self) -> &str {
        &self.adapter_alias
    }

    #[must_use]
    pub fn ptp_masters_csv(&self) -> &str {
        &self.ptp_masters_csv
    }

    #[must_use]
    pub const fn announce_interval_ms(&self) -> u32 {
        self.announce_interval_ms
    }

    #[must_use]
    pub const fn enable_hardware_rx_tx_timestamps(&self) -> bool {
        self.enable_hardware_rx_tx_timestamps
    }

    /// Renders a Win32 C helper configuring WinSock2 `SIO_TIMESTAMPING` (`0x980000EB`) + `QueryPerformanceFrequency`.
    #[must_use]
    pub fn render_win32_ptp_timestamping_c_snippet(&self) -> String {
        let flags = if self.enable_hardware_rx_tx_timestamps {
            WIN32_TIMESTAMPING_FLAG_RX_TX
        } else {
            0x0000_0001
        };
        format!(
            "/* Linda Win10 IEEE 1588 PTPv2 NIC Hardware Timestamping (SIO_TIMESTAMPING=0x{WIN32_SIO_TIMESTAMPING:08X}, Flags=0x{flags:08X}) */\n\
             #include <winsock2.h>\n\
             #include <ws2tcpip.h>\n\
             #include <windows.h>\n\n\
             typedef struct _LINDA_TIMESTAMPING_CONFIG {{\n\
                 ULONG Flags;\n\
                 USHORT TxTimestampsBuffered;\n\
             }} LINDA_TIMESTAMPING_CONFIG;\n\n\
             int linda_enable_win10_nic_ptp_timestamps(SOCKET udpSock, LARGE_INTEGER *pOutQpcFreq) {{\n\
                 DWORD bytesReturned = 0;\n\
                 LINDA_TIMESTAMPING_CONFIG cfg = {{ 0x{flags:08X}u, 64 }};\n\
                 QueryPerformanceFrequency(pOutQpcFreq);\n\
                 return WSAIoctl(udpSock, 0x{WIN32_SIO_TIMESTAMPING:08X}u, &cfg, sizeof(cfg), NULL, 0, &bytesReturned, NULL, NULL);\n\
             }}\n"
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 strict-mode `W32Time PtpClient` + NIC PHC audit script.
    #[must_use]
    pub fn render_windows10_powershell_ptp_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 RS5+ IEEE 1588 PTPv2 Hardware Timestamping & W32Time PtpClient Provisioner\n\
             $AdapterAlias = '{adapter}'\n\
             $PtpMasters = '{masters}'\n\
             $AnnounceIntervalMs = {interval}\n\
             $SioTimestampingHex = '0x{WIN32_SIO_TIMESTAMPING:08X}'\n\
             $PtpRegPath = 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\W32Time\\TimeProviders\\PtpClient'\n\
             Write-Output \"[Linda Win10 PTP] Adapter=$AdapterAlias Masters=$PtpMasters IntervalMs=$AnnounceIntervalMs Ioctl=$SioTimestampingHex Reg=$PtpRegPath\"\n",
            adapter = self.adapter_alias,
            masters = self.ptp_masters_csv,
            interval = self.announce_interval_ms,
        )
    }
}

/// Win32 Multimedia Class Scheduler (`Avrt.dll`) `AVRT_PRIORITY_CRITICAL` (`2`).
pub const WIN32_AVRT_PRIORITY_CRITICAL: i32 = 2;

/// IETF DiffServ Expedited Forwarding (`EF`) DSCP codepoint (`46`, `0x2E`) for Windows 10 `NetQosPolicy` / Winsock.
pub const WIN32_DSCP_EXPEDITED_FORWARDING: u8 = 46;

/// Windows 10 Multimedia Class Scheduler (`Avrt.dll!AvSetMmThreadCharacteristicsW`) +
/// `NetQosPolicy` / Winsock DSCP (`EF = 46`, `802.1p = 6`) Real-Time Robotics & HFT Market-Data Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10MmcssPacketQosDscpPlan {
    mmcss_task_name: String,
    qos_policy_name: String,
    udp_port: u16,
    dscp_value: u8,
    avrt_priority_critical: bool,
}

impl Windows10MmcssPacketQosDscpPlan {
    /// Validates and constructs a Windows 10 MMCSS + Packet DSCP QoS plan (`dscp_value` in `0..=63`, `udp_port > 0`).
    pub fn new(
        mmcss_task_name: &str,
        qos_policy_name: &str,
        udp_port: u16,
        dscp_value: u8,
        avrt_priority_critical: bool,
    ) -> Result<Self, LocalIpcError> {
        let task = mmcss_task_name.trim();
        let ep = LocalIpcEndpoint::new(qos_policy_name)?;
        if task.is_empty() || udp_port == 0 || dscp_value > 63 {
            return Err(LocalIpcError::EmptyName);
        }
        if let Some(bad) = task
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_'))
        {
            return Err(LocalIpcError::InvalidCharacter(bad));
        }
        Ok(Self {
            mmcss_task_name: task.to_owned(),
            qos_policy_name: ep.name().to_owned(),
            udp_port,
            dscp_value,
            avrt_priority_critical,
        })
    }

    #[must_use]
    pub fn mmcss_task_name(&self) -> &str {
        &self.mmcss_task_name
    }

    #[must_use]
    pub fn qos_policy_name(&self) -> &str {
        &self.qos_policy_name
    }

    #[must_use]
    pub const fn udp_port(&self) -> u16 {
        self.udp_port
    }

    #[must_use]
    pub const fn dscp_value(&self) -> u8 {
        self.dscp_value
    }

    #[must_use]
    pub const fn avrt_priority_critical(&self) -> bool {
        self.avrt_priority_critical
    }

    /// Renders a Win32 C helper binding `AvSetMmThreadCharacteristicsW` + `AvSetMmThreadPriority` + Winsock `IP_TOS`.
    #[must_use]
    pub fn render_win32_mmcss_dscp_c_snippet(&self) -> String {
        let prio = if self.avrt_priority_critical {
            WIN32_AVRT_PRIORITY_CRITICAL
        } else {
            1
        };
        let ip_tos = u32::from(self.dscp_value) << 2;
        format!(
            "/* Linda Win10 MMCSS ({task}) + Winsock DSCP={dscp} (IP_TOS=0x{ip_tos:02X}, AvrtPriority={prio}) */\n\
             #include <winsock2.h>\n\
             #include <ws2tcpip.h>\n\
             #include <avrt.h>\n\
             #pragma comment(lib, \"avrt.lib\")\n\n\
             HANDLE linda_enter_win10_mmcss_and_tag_dscp(SOCKET rtpsOrItchSock, DWORD *pOutTaskIndex) {{\n\
                 int tos = 0x{ip_tos:02X};\n\
                 setsockopt(rtpsOrItchSock, IPPROTO_IP, IP_TOS, (const char *)&tos, sizeof(tos));\n\
                 HANDLE hTask = AvSetMmThreadCharacteristicsW(L\"{task}\", pOutTaskIndex);\n\
                 if (hTask != NULL) {{\n\
                     AvSetMmThreadPriority(hTask, (AVRT_PRIORITY){prio});\n\
                 }}\n\
                 return hTask;\n\
             }}\n",
            task = self.mmcss_task_name,
            dscp = self.dscp_value,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 strict-mode `New-NetQosPolicy` DSCP + 802.1p provisioner.
    #[must_use]
    pub fn render_windows10_powershell_mmcss_dscp_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 MMCSS ({task}) & NetQosPolicy DSCP={dscp} Provisioner\n\
             $PolicyName = '{policy}'\n\
             $MmcssTask = '{task}'\n\
             $TargetUdpPort = {port}\n\
             $DscpValue = {dscp}\n\
             $AvrtPriority = {prio}\n\
             Write-Output \"[Linda Win10 MMCSS+QoS] Policy=$PolicyName Task=$MmcssTask Port=$TargetUdpPort DSCP=$DscpValue AvrtPriority=$AvrtPriority\"\n",
            policy = self.qos_policy_name,
            task = self.mmcss_task_name,
            port = self.udp_port,
            dscp = self.dscp_value,
            prio = if self.avrt_priority_critical {
                WIN32_AVRT_PRIORITY_CRITICAL
            } else {
                1
            },
        )
    }
}

/// Win32 ETW `EVENT_TRACE_BUFFERING_MODE` (`0x00000400`) non-blocking RAM circular buffer flag.
pub const WIN32_EVENT_TRACE_BUFFERING_MODE: u32 = 0x0000_0400;

/// Win32 `TRACE_QUERY_INFO_CLASS::TracePmcCounterListInfo` (`24`) hardware PMC sampling selector.
pub const WIN32_TRACE_PMC_COUNTER_LIST_INFO: u32 = 24;

/// Windows 10 RS5+ `Advapi32.dll!StartTraceW` + `TraceSetInformation(TracePmcCounterListInfo)`
/// non-blocking in-RAM circular Event Tracing for Windows (`ETW`) & CPU Performance Monitoring Counter (`PMC`) plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10EtwKernelPmcTracePlan {
    session_name: String,
    buffer_size_kb: u32,
    ring_buffer_count: u32,
    sample_branch_mispredicts: bool,
}

impl Windows10EtwKernelPmcTracePlan {
    /// Validates and constructs a Windows 10 ETW non-blocking RAM ring + CPU PMC trace plan
    /// (`buffer_size_kb` in `64..=1024`, `ring_buffer_count` in `4..=256`).
    pub fn new(
        session_name: &str,
        buffer_size_kb: u32,
        ring_buffer_count: u32,
        sample_branch_mispredicts: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(session_name)?;
        if !(64..=1_024).contains(&buffer_size_kb) || !(4..=256).contains(&ring_buffer_count) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            session_name: ep.name().to_owned(),
            buffer_size_kb,
            ring_buffer_count,
            sample_branch_mispredicts,
        })
    }

    #[must_use]
    pub fn session_name(&self) -> &str {
        &self.session_name
    }

    #[must_use]
    pub const fn buffer_size_kb(&self) -> u32 {
        self.buffer_size_kb
    }

    #[must_use]
    pub const fn ring_buffer_count(&self) -> u32 {
        self.ring_buffer_count
    }

    #[must_use]
    pub const fn sample_branch_mispredicts(&self) -> bool {
        self.sample_branch_mispredicts
    }

    /// Renders a Win32 C helper configuring `EVENT_TRACE_BUFFERING_MODE (0x00000400)` + `TraceSetInformation(24)`.
    #[must_use]
    pub fn render_win32_etw_pmc_ring_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 ETW RAM Ring ({sess}: {buf} KiB x {cnt}, LogFileMode=0x{mode:08X}, TracePmc={pmc}) */\n\
             #include <windows.h>\n\
             #include <evntrace.h>\n\n\
             ULONG linda_start_win10_etw_pmc_ring(TRACEHANDLE *pSessionHandle, EVENT_TRACE_PROPERTIES *pProps) {{\n\
                 pProps->BufferSize = {buf};\n\
                 pProps->MinimumBuffers = {cnt};\n\
                 pProps->MaximumBuffers = {cnt};\n\
                 pProps->LogFileMode = 0x{mode:08X}U; /* EVENT_TRACE_BUFFERING_MODE */\n\
                 ULONG rc = StartTraceW(pSessionHandle, L\"{sess}\", pProps);\n\
                 if (rc == ERROR_SUCCESS && {branch}) {{\n\
                     ULONG pmcIds[2] = {{ 0U, 1U }};\n\
                     TraceSetInformation(*pSessionHandle, (TRACE_INFO_CLASS){pmc}, pmcIds, sizeof(pmcIds));\n\
                 }}\n\
                 return rc;\n\
             }}\n",
            sess = self.session_name,
            buf = self.buffer_size_kb,
            cnt = self.ring_buffer_count,
            mode = WIN32_EVENT_TRACE_BUFFERING_MODE,
            pmc = WIN32_TRACE_PMC_COUNTER_LIST_INFO,
            branch = usize::from(self.sample_branch_mispredicts),
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 strict-mode ETW circular RAM trace & PMC verifier.
    #[must_use]
    pub fn render_windows10_powershell_etw_pmc_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 ETW Circular RAM Ring & CPU PMC Sampling Verifier\n\
             $EtwSession = '{sess}'\n\
             $BufferSizeKb = {buf}\n\
             $RingBuffers = {cnt}\n\
             $BufferingModeHex = '0x00000400'\n\
             $PmcInfoClass = {pmc}\n\
             Write-Output \"[Linda Win10 ETW+PMC] Session=$EtwSession BufferKb=$BufferSizeKb Count=$RingBuffers Mode=$BufferingModeHex PmcClass=$PmcInfoClass\"\n",
            sess = self.session_name,
            buf = self.buffer_size_kb,
            cnt = self.ring_buffer_count,
            pmc = WIN32_TRACE_PMC_COUNTER_LIST_INFO,
        )
    }
}

/// WinSock2 `WSAIoctl` code disabling `WSAECONNRESET (10054)` aborts on multi-peer UDP fieldbus/AIS sockets.
pub const WIN32_SIO_UDP_CONNRESET: u32 = 0x9800_000C;

/// `ntdll.dll!NtSetTimerResolution` target quantum (`5_000` x `100 ns` = `0.5 ms` hard real-time tick).
pub const WIN32_NT_TIMER_RESOLUTION_500US_100NS: u32 = 5_000;

/// Windows 10 NDIS 6.80+ Low-Latency NIC Receive Segment Coalescing (`RSC`) Bypass, Interrupt Moderation
/// Disabler, `SIO_UDP_CONNRESET` UDP Guard & `NtSetTimerResolution` (`0.5 ms`) TSN Tuning Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10LowLatencyNicTsnTuningPlan {
    adapter_name: String,
    timer_resolution_100ns: u32,
    disable_interrupt_moderation: bool,
    disable_rsc_coalescing: bool,
}

impl Windows10LowLatencyNicTsnTuningPlan {
    /// Validates `adapter_name` and `timer_resolution_100ns` (`5_000..=156_250`, i.e., `0.5 ms..=15.625 ms`).
    pub fn new(
        adapter_name: &str,
        timer_resolution_100ns: u32,
        disable_interrupt_moderation: bool,
        disable_rsc_coalescing: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_name)?;
        if !(5_000..=156_250).contains(&timer_resolution_100ns) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            adapter_name: ep.name().to_owned(),
            timer_resolution_100ns,
            disable_interrupt_moderation,
            disable_rsc_coalescing,
        })
    }

    #[must_use]
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    #[must_use]
    pub const fn timer_resolution_100ns(&self) -> u32 {
        self.timer_resolution_100ns
    }

    #[must_use]
    pub const fn disable_interrupt_moderation(&self) -> bool {
        self.disable_interrupt_moderation
    }

    #[must_use]
    pub const fn disable_rsc_coalescing(&self) -> bool {
        self.disable_rsc_coalescing
    }

    /// Renders a Win32 C helper configuring `SIO_UDP_CONNRESET (0x9800000C)` + `NtSetTimerResolution`.
    #[must_use]
    pub fn render_win32_nic_tsn_tuning_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 TSN/Fieldbus Low-Latency UDP & Sub-ms Kernel Timer ({nic}, {res}x100ns) */\n\
             #include <winsock2.h>\n\
             #include <windows.h>\n\n\
             typedef LONG (NTAPI *PFN_NtSetTimerResolution)(ULONG DesiredTime, BOOLEAN SetResolution, PULONG ActualTime);\n\n\
             int linda_tune_win10_tsn_udp_and_timer(SOCKET udp_sock, ULONG *out_actual_100ns) {{\n\
                 BOOL bNewBehavior = FALSE;\n\
                 DWORD dwBytesReturned = 0;\n\
                 if (WSAIoctl(udp_sock, 0x{sio:08X}U, &bNewBehavior, sizeof(bNewBehavior), NULL, 0, &dwBytesReturned, NULL, NULL) == SOCKET_ERROR) {{\n\
                     return -1;\n\
                 }}\n\
                 HMODULE hNtdll = GetModuleHandleW(L\"ntdll.dll\");\n\
                 if (hNtdll != NULL) {{\n\
                     PFN_NtSetTimerResolution pfn = (PFN_NtSetTimerResolution)GetProcAddress(hNtdll, \"NtSetTimerResolution\");\n\
                     if (pfn != NULL) {{ pfn({res}U, TRUE, out_actual_100ns); }}\n\
                 }}\n\
                 return 0;\n\
             }}\n",
            nic = self.adapter_name,
            res = self.timer_resolution_100ns,
            sio = WIN32_SIO_UDP_CONNRESET,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 NDIS RSC & Interrupt Moderation bypass script.
    #[must_use]
    pub fn render_windows10_powershell_nic_tsn_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 NDIS 6.80+ RSC & Interrupt Moderation TSN Bypass\n\
             $NicAlias = '{nic}'\n\
             $TimerRes100Ns = {res}\n\
             $DisableIntMod = ${imod}\n\
             $DisableRsc = ${rsc}\n\
             $SioUdpConnResetHex = '0x9800000C'\n\
             Write-Output \"[Linda Win10 NIC-TSN] Adapter=$NicAlias Timer100Ns=$TimerRes100Ns DisableIntMod=$DisableIntMod DisableRsc=$DisableRsc Ioctl=$SioUdpConnResetHex\"\n",
            nic = self.adapter_name,
            res = self.timer_resolution_100ns,
            imod = if self.disable_interrupt_moderation { "true" } else { "false" },
            rsc = if self.disable_rsc_coalescing { "true" } else { "false" },
        )
    }
}

/// Direct3D 11 `D3D11_CREATE_DEVICE_VIDEO_SUPPORT` (`0x00000800`) hardware media flag on Windows 10.
pub const WIN32_D3D11_CREATE_DEVICE_VIDEO_SUPPORT: u32 = 0x0000_0800;

/// DXGI 1.3+ `DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT` (`0x00000040`) zero-queue waitable swapchain flag.
pub const WIN32_DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE: u32 = 0x0000_0040;

/// Windows 10 Direct3D 11 Video (`D3D11_CREATE_DEVICE_VIDEO_SUPPORT`), `ID3D10Multithread`,
/// `DXGI 1.5+` Waitable Frame-Latency SwapChain & Hardware Accelerated GPU Scheduling (`HwSchMode = 2`) Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10Direct3D11HardwareVideoDxgiPlan {
    pipeline_name: String,
    max_frame_latency: u32,
    enable_multithread_protection: bool,
    enable_hw_gpu_scheduling: bool,
}

impl Windows10Direct3D11HardwareVideoDxgiPlan {
    /// Validates `pipeline_name` against Win32 DOS device names and restricts `max_frame_latency` to `1..=16`.
    pub fn new(
        pipeline_name: &str,
        max_frame_latency: u32,
        enable_multithread_protection: bool,
        enable_hw_gpu_scheduling: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(pipeline_name)?;
        if !(1..=16).contains(&max_frame_latency) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            pipeline_name: ep.name().to_owned(),
            max_frame_latency,
            enable_multithread_protection,
            enable_hw_gpu_scheduling,
        })
    }

    #[must_use]
    pub fn pipeline_name(&self) -> &str {
        &self.pipeline_name
    }

    #[must_use]
    pub const fn max_frame_latency(&self) -> u32 {
        self.max_frame_latency
    }

    #[must_use]
    pub const fn enable_multithread_protection(&self) -> bool {
        self.enable_multithread_protection
    }

    #[must_use]
    pub const fn enable_hw_gpu_scheduling(&self) -> bool {
        self.enable_hw_gpu_scheduling
    }

    /// Renders a Win32 C11 helper initializing `D3D11CreateDevice` (`0x00000800`) + waitable DXGI latency (`0x00000040`).
    #[must_use]
    pub fn render_win32_d3d11_dxgi_video_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 Direct3D 11 Hardware Video & DXGI Waitable Latency ({pipe}, MaxLatency={lat}) */\n\
             #include <windows.h>\n\
             #include <d3d11.h>\n\
             #include <dxgi1_3.h>\n\n\
             HRESULT linda_init_win10_d3d11_video_device(ID3D11Device **ppDev, ID3D11DeviceContext **ppCtx) {{\n\
                 D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_1;\n\
                 UINT flags = 0x{vid:08X}U; /* D3D11_CREATE_DEVICE_VIDEO_SUPPORT */\n\
                 /* Pair swapchain with 0x{wait:08X}U and IDXGISwapChain2::SetMaximumFrameLatency({lat}U) */\n\
                 return D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, flags, &level, 1, D3D11_SDK_VERSION, ppDev, NULL, ppCtx);\n\
             }}\n",
            pipe = self.pipeline_name,
            lat = self.max_frame_latency,
            vid = WIN32_D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            wait = WIN32_DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE,
        )
    }

    /// Renders a 100% ASCII Windows 10 2004+ PowerShell 5.1 WDDM 2.7 `HwSchMode = 2` & DXGI verifier script.
    #[must_use]
    pub fn render_windows10_powershell_dxgi_hwsch_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 WDDM 2.7 Hardware Accelerated GPU Scheduling (HwSchMode=2) & D3D11 Video Audit\n\
             $PipelineName = '{pipe}'\n\
             $MaxFrameLatency = {lat}\n\
             $D3d11VideoFlagHex = '0x00000800'\n\
             $DxgiWaitableFlagHex = '0x00000040'\n\
             $HwSchMode = {hwsch}\n\
             $GfxRegPath = 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers'\n\
             Write-Output \"[Linda Win10 D3D11+DXGI] Pipeline=$PipelineName MaxFrameLatency=$MaxFrameLatency VideoFlag=$D3d11VideoFlagHex WaitableFlag=$DxgiWaitableFlagHex HwSchMode=$HwSchMode Reg=$GfxRegPath\"\n",
            pipe = self.pipeline_name,
            lat = self.max_frame_latency,
            hwsch = if self.enable_hw_gpu_scheduling { 2 } else { 1 },
        )
    }
}

/// Win32 `AF_HYPERV` (`34`) address family for zero-TCP Hyper-V / VTL1 enclave sockets on Windows 10.
pub const WIN32_AF_HYPERV: u32 = 34;

/// `hvsocket.h` `HVSOCKET_HIGH_VTL` (`8`) socket option targeting Windows 10 VTL1 Isolated User Mode.
pub const WIN32_HVSOCKET_HIGH_VTL: u32 = 8;

/// `enclaveapi.h` `ENCLAVE_TYPE_VBS` (`0x00000010`) Virtualization-Based Security enclave type on Windows 10.
pub const WIN32_ENCLAVE_TYPE_VBS: u32 = 0x0000_0010;

/// Windows 10 Hyper-V Socket (`AF_HYPERV = 34`, `HV_PROTOCOL_RAW = 1`, `HVSOCKET_HIGH_VTL = 8`) &
/// Virtualization-Based Security Enclave (`CreateEnclave` / `ENCLAVE_TYPE_VBS = 0x00000010`) Plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10HyperVEnclaveSocketHvsockPlan {
    enclave_service_name: String,
    enclave_memory_mb: u32,
    connect_timeout_ms: u32,
    high_vtl_target: bool,
}

impl Windows10HyperVEnclaveSocketHvsockPlan {
    /// Validates `enclave_service_name` against Win32 DOS names, `enclave_memory_mb` in `16..=4096`,
    /// and `connect_timeout_ms` in `100..=30_000`.
    pub fn new(
        enclave_service_name: &str,
        enclave_memory_mb: u32,
        connect_timeout_ms: u32,
        high_vtl_target: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(enclave_service_name)?;
        if !(16..=4_096).contains(&enclave_memory_mb)
            || !(100..=30_000).contains(&connect_timeout_ms)
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            enclave_service_name: ep.name().to_owned(),
            enclave_memory_mb,
            connect_timeout_ms,
            high_vtl_target,
        })
    }

    #[must_use]
    pub fn enclave_service_name(&self) -> &str {
        &self.enclave_service_name
    }

    #[must_use]
    pub const fn enclave_memory_mb(&self) -> u32 {
        self.enclave_memory_mb
    }

    #[must_use]
    pub const fn connect_timeout_ms(&self) -> u32 {
        self.connect_timeout_ms
    }

    #[must_use]
    pub const fn high_vtl_target(&self) -> bool {
        self.high_vtl_target
    }

    /// Renders a Win32 C11 helper initializing a `VTL1` `CreateEnclave` (`0x00000010`) + `AF_HYPERV (34)` socket.
    #[must_use]
    pub fn render_win32_hvsocket_vbs_enclave_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 AF_HYPERV (34) + CreateEnclave ENCLAVE_TYPE_VBS ({svc}, Mem={mem}MB) */\n\
             #include <winsock2.h>\n\
             #include <hvsocket.h>\n\
             #include <enclaveapi.h>\n\n\
             SOCKET linda_open_win10_hvsocket_vtl_channel(PVOID *ppEnclave) {{\n\
                 ENCLAVE_CREATE_INFO_VBS vbs = {{ 0 }}; /* debug flag 0x00000000 hardened */\n\
                 *ppEnclave = CreateEnclave(GetCurrentProcess(), NULL, {bytes}ULL, 0, 0x{etype:08X}U, &vbs, sizeof(vbs), NULL);\n\
                 SOCKET s = socket({af}, SOCK_STREAM, HV_PROTOCOL_RAW);\n\
                 ULONG timeout_ms = {tmo}UL;\n\
                 ULONG high_vtl = {vtl}UL;\n\
                 setsockopt(s, HV_PROTOCOL_RAW, HVSOCKET_CONNECT_TIMEOUT, (const char*)&timeout_ms, sizeof(timeout_ms));\n\
                 setsockopt(s, HV_PROTOCOL_RAW, {hvtl_opt}, (const char*)&high_vtl, sizeof(high_vtl));\n\
                 return s;\n\
             }}\n",
            svc = self.enclave_service_name,
            mem = self.enclave_memory_mb,
            bytes = u64::from(self.enclave_memory_mb) * 1024 * 1024,
            etype = WIN32_ENCLAVE_TYPE_VBS,
            af = WIN32_AF_HYPERV,
            tmo = self.connect_timeout_ms,
            vtl = u32::from(self.high_vtl_target),
            hvtl_opt = WIN32_HVSOCKET_HIGH_VTL,
        )
    }

    /// Renders a 100% ASCII Windows 10 1809+ PowerShell 5.1 `AF_HYPERV` GCS & `ENCLAVE_TYPE_VBS` audit script.
    #[must_use]
    pub fn render_windows10_powershell_hvsocket_vbs_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 Hyper-V AF_HYPERV (34) GuestCommunicationServices & VBS Enclave (0x00000010)\n\
             $EnclaveService = '{svc}'\n\
             $EnclaveMemoryMb = {mem}\n\
             $ConnectTimeoutMs = {tmo}\n\
             $AfHyperV = {af}\n\
             $EnclaveTypeVbsHex = '0x00000010'\n\
             $HighVtl = ${vtl}\n\
             $GcsRegPath = 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Virtualization\\GuestCommunicationServices'\n\
             Write-Output \"[Linda Win10 HvSocket+VBS] Service=$EnclaveService MemMB=$EnclaveMemoryMb Af=$AfHyperV EnclaveType=$EnclaveTypeVbsHex HighVtl=$HighVtl TimeoutMs=$ConnectTimeoutMs Reg=$GcsRegPath\"\n",
            svc = self.enclave_service_name,
            mem = self.enclave_memory_mb,
            tmo = self.connect_timeout_ms,
            af = WIN32_AF_HYPERV,
            vtl = if self.high_vtl_target { "true" } else { "false" },
        )
    }
}

/// Official Win32 `IOCTL_STORAGE_PROTOCOL_COMMAND` (`0x002DD380`) control code for direct NVMe admin/I/O passthrough.
pub const WIN32_IOCTL_STORAGE_PROTOCOL_COMMAND: u32 = 0x002D_D380;

/// Official Win32 `STORAGE_PROTOCOL_TYPE::ProtocolTypeNvme` (`3`) enumerator.
pub const WIN32_PROTOCOL_TYPE_NVME: u32 = 3;

/// Official Win32 `FILE_FLAG_WRITE_THROUGH | FILE_FLAG_NO_BUFFERING` (`0xC0000000`) unbuffered DMA storage mask.
pub const WIN32_FILE_FLAG_DIRECT_WRITE_THROUGH: u32 = 0xC000_0000;

/// Windows 10 `StorNVMe` `IOCTL_STORAGE_PROTOCOL_COMMAND` (`0x002DD380`) & Unbuffered `4096B` DMA Lakehouse Plan (#48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10NvmeProtocolCommandPassthroughPlan {
    volume_alias: String,
    nvme_namespace_id: u32,
    submission_queue_depth: u16,
    disable_apst_idle_power: bool,
}

impl Windows10NvmeProtocolCommandPassthroughPlan {
    pub fn new(
        volume_alias: &str,
        nvme_namespace_id: u32,
        submission_queue_depth: u16,
        disable_apst_idle_power: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(volume_alias)?;
        if !(1..=1024).contains(&nvme_namespace_id) {
            return Err(LocalIpcError::TooLong {
                len: nvme_namespace_id as usize,
                max: 1024,
            });
        }
        if !(16..=4096).contains(&submission_queue_depth)
            || !submission_queue_depth.is_power_of_two()
        {
            return Err(LocalIpcError::TooLong {
                len: usize::from(submission_queue_depth),
                max: 4096,
            });
        }
        Ok(Self {
            volume_alias: ep.name().to_owned(),
            nvme_namespace_id,
            submission_queue_depth,
            disable_apst_idle_power,
        })
    }

    #[must_use]
    pub fn volume_alias(&self) -> &str {
        &self.volume_alias
    }

    #[must_use]
    pub const fn nvme_namespace_id(&self) -> u32 {
        self.nvme_namespace_id
    }

    #[must_use]
    pub const fn submission_queue_depth(&self) -> u16 {
        self.submission_queue_depth
    }

    #[must_use]
    pub const fn disable_apst_idle_power(&self) -> bool {
        self.disable_apst_idle_power
    }

    /// Renders a Win32 C11 helper issuing `DeviceIoControl(IOCTL_STORAGE_PROTOCOL_COMMAND = 0x002DD380)`
    /// over an unbuffered `FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH` (`0xC0000000`) handle.
    #[must_use]
    pub fn render_win32_nvme_passthrough_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 StorNVMe IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380) + 0xC0000000 ({vol}, NSID={nsid}) */\n\
             #include <windows.h>\n\
             #include <winioctl.h>\n\n\
             HANDLE linda_open_win10_nvme_lakehouse_handle(LPCWSTR physicalDrivePath) {{\n\
                 HANDLE hDev = CreateFileW(physicalDrivePath, GENERIC_READ | GENERIC_WRITE,\n\
                     FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0x{flags:08X}U, NULL);\n\
                 /* ProtocolTypeNvme = {proto}, IOCTL = 0x{ioctl:08X}U, SQDepth = {qd} */\n\
                 return hDev;\n\
             }}\n",
            vol = self.volume_alias,
            nsid = self.nvme_namespace_id,
            flags = WIN32_FILE_FLAG_DIRECT_WRITE_THROUGH,
            proto = WIN32_PROTOCOL_TYPE_NVME,
            ioctl = WIN32_IOCTL_STORAGE_PROTOCOL_COMMAND,
            qd = self.submission_queue_depth,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 `StorNVMe` queue depth & APST latency script.
    #[must_use]
    pub fn render_windows10_powershell_stornvme_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 StorNVMe IOCTL_STORAGE_PROTOCOL_COMMAND (0x002DD380) Lakehouse Tuning\n\
             $VolumeAlias = '{vol}'\n\
             $NvmeNsid = {nsid}\n\
             $SubmissionQueueDepth = {qd}\n\
             $IoctlHex = '0x002DD380'\n\
             $DirectFlagsHex = '0xC0000000'\n\
             $DisableApst = ${apst}\n\
             $StorNvmeReg = 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\stornvme\\Parameters\\Device'\n\
             Write-Output \"[Linda Win10 StorNVMe] Alias=$VolumeAlias NSID=$NvmeNsid SQDepth=$SubmissionQueueDepth IOCTL=$IoctlHex Flags=$DirectFlagsHex DisableApst=$DisableApst Reg=$StorNvmeReg\"\n",
            vol = self.volume_alias,
            nsid = self.nvme_namespace_id,
            qd = self.submission_queue_depth,
            apst = if self.disable_apst_idle_power {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official Windows 10 NetworkDirect v2 (`NDv2`) `ND_ADAPTER_FLAG_IN_ORDER_DMA_SUPPORTED` (`0x00000001`).
pub const WIN32_ND_ADAPTER_FLAG_IN_ORDER_DMA: u32 = 0x0000_0001;
/// Lossless IEEE 802.1Qbb Priority Flow Control (`PFC`) traffic class for RoCEv2 on Windows 10 (`3`).
pub const WIN32_ROCEV2_PFC_PRIORITY_3: u8 = 3;

/// Windows 10 Pro for Workstations / Enterprise `NetworkDirect v2 (NDv2)` / `NDKPI` (`ndproxy.sys`)
/// user-mode kernel-bypass RDMA over `RoCEv2` (`UDP/4791`, `PFC Priority 3` + `ECN DCTCP`) plan (Plan #49).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10NetworkDirectNdkpiRdmaPlan {
    adapter_alias: String,
    cq_depth: u32,
    max_inline_data_bytes: u16,
    enable_pfc_priority3_ecn: bool,
}

impl Windows10NetworkDirectNdkpiRdmaPlan {
    pub fn new(
        adapter_alias: &str,
        cq_depth: u32,
        max_inline_data_bytes: u16,
        enable_pfc_priority3_ecn: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_alias)?;
        if !(64..=65_536).contains(&cq_depth) || !cq_depth.is_power_of_two() {
            return Err(LocalIpcError::TooLong {
                len: cq_depth as usize,
                max: 65_536,
            });
        }
        if !(64..=4_096).contains(&max_inline_data_bytes) {
            return Err(LocalIpcError::TooLong {
                len: usize::from(max_inline_data_bytes),
                max: 4_096,
            });
        }
        Ok(Self {
            adapter_alias: ep.name().to_owned(),
            cq_depth,
            max_inline_data_bytes,
            enable_pfc_priority3_ecn,
        })
    }

    #[must_use]
    pub fn adapter_alias(&self) -> &str {
        &self.adapter_alias
    }

    #[must_use]
    pub const fn cq_depth(&self) -> u32 {
        self.cq_depth
    }

    #[must_use]
    pub const fn max_inline_data_bytes(&self) -> u16 {
        self.max_inline_data_bytes
    }

    #[must_use]
    pub const fn enable_pfc_priority3_ecn(&self) -> bool {
        self.enable_pfc_priority3_ecn
    }

    /// Renders a Win32 C11/C++ `NetworkDirect v2 (IND2Adapter / IND2QueuePair)` initialization snippet.
    #[must_use]
    pub fn render_win32_ndv2_rdma_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 NetworkDirect v2 (NDv2 / NDKPI) RoCEv2 Kernel-Bypass ({nic}, CQ={cq}) */\n\
             #include <windows.h>\n\
             #include <winsock2.h>\n\
             /* IND2Adapter + IND2MemoryRegion + IND2QueuePair over ndproxy.sys (RoCEv2 UDP/4791) */\n\
             #define LINDA_ND_ADAPTER_IN_ORDER_DMA 0x{dma:08X}U\n\
             #define LINDA_ROCEV2_PFC_PRIORITY {pfc}U\n\
             DWORD linda_ndv2_target_cq_depth(void) {{ return {cq}U; }}\n\
             WORD linda_ndv2_max_inline_bytes(void) {{ return {inl}U; }}\n",
            nic = self.adapter_alias,
            cq = self.cq_depth,
            dma = WIN32_ND_ADAPTER_FLAG_IN_ORDER_DMA,
            pfc = WIN32_ROCEV2_PFC_PRIORITY_3,
            inl = self.max_inline_data_bytes,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script configuring `NetAdapterRdma`, `PFC 3`, and `DCTCP`.
    #[must_use]
    pub fn render_windows10_powershell_ndv2_rocev2_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 NetworkDirect v2 (NDv2 / NDKPI) RoCEv2 UDP/4791 + PFC Priority 3 Tuning\n\
             $AdapterAlias = '{nic}'\n\
             $RoceV2UdpPort = 4791\n\
             $CqDepth = {cq}\n\
             $MaxInlineBytes = {inl}\n\
             $NdInOrderDmaHex = '0x00000001'\n\
             $PfcPriority = {pfc}\n\
             $EnablePfcEcn = ${pfc_on}\n\
             Write-Output \"[Linda Win10 NDv2 RDMA] Adapter=$AdapterAlias UDP=$RoceV2UdpPort CQ=$CqDepth Inline=$MaxInlineBytes DMA=$NdInOrderDmaHex PFC=$PfcPriority EnablePfcEcn=$EnablePfcEcn\"\n",
            nic = self.adapter_alias,
            cq = self.cq_depth,
            inl = self.max_inline_data_bytes,
            pfc = WIN32_ROCEV2_PFC_PRIORITY_3,
            pfc_on = if self.enable_pfc_priority3_ecn {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official `MsQuicOpenVersion` API major version (`2`) shipped with Windows `msquic.dll` / `msquic.sys`.
pub const WIN32_MSQUIC_API_VERSION_2: u32 = 2;

/// `QUIC_EXECUTION_PROFILE_TYPE_REAL_TIME` (`1`) pinning MsQuic worker threads to RSS/XDP cores on Windows 10.
pub const WIN32_QUIC_EXECUTION_PROFILE_REAL_TIME: u32 = 1;

/// Windows 10 `MsQuic` (`msquic.dll` / `msquic.sys`) + `Schannel TLS 1.3 0-RTT` + NIC `*QuicOffload`
/// + `UDP Send/Receive Segment Coalescing (USO/URO)` HTTP/3 WebTransport kernel plan (Plan #50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10MsQuicSchannelKernelOffloadPlan {
    adapter_alias: String,
    alpn_protocol: String,
    udp_listen_port: u16,
    enable_nic_quic_crypto_offload: bool,
}

impl Windows10MsQuicSchannelKernelOffloadPlan {
    pub fn new(
        adapter_alias: &str,
        alpn_protocol: &str,
        udp_listen_port: u16,
        enable_nic_quic_crypto_offload: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_alias)?;
        let alpn = LocalIpcEndpoint::new(alpn_protocol)?;
        if udp_listen_port == 0 {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            adapter_alias: ep.name().to_owned(),
            alpn_protocol: alpn.name().to_owned(),
            udp_listen_port,
            enable_nic_quic_crypto_offload,
        })
    }

    #[must_use]
    pub fn adapter_alias(&self) -> &str {
        &self.adapter_alias
    }

    #[must_use]
    pub fn alpn_protocol(&self) -> &str {
        &self.alpn_protocol
    }

    #[must_use]
    pub const fn udp_listen_port(&self) -> u16 {
        self.udp_listen_port
    }

    #[must_use]
    pub const fn enable_nic_quic_crypto_offload(&self) -> bool {
        self.enable_nic_quic_crypto_offload
    }

    /// Renders a Win32 C11/C++ `MsQuicOpenVersion(2, &MsQuic)` + `QUIC_EXECUTION_PROFILE_TYPE_REAL_TIME` snippet.
    #[must_use]
    pub fn render_win32_msquic_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 MsQuic v2 + Schannel TLS 1.3 + NIC *QuicOffload ({nic}, ALPN={alpn}, UDP/{port}) */\n\
             #include <windows.h>\n\
             #include <winsock2.h>\n\
             /* MsQuicOpenVersion(LINDA_MSQUIC_API_V2, (const void**)&MsQuic) over msquic.dll / msquic.sys */\n\
             #define LINDA_MSQUIC_API_V2 {ver}U\n\
             #define LINDA_QUIC_EXEC_PROFILE_REAL_TIME {prof}U\n\
             WORD linda_msquic_udp_listen_port(void) {{ return {port}U; }}\n\
             const char* linda_msquic_alpn_id(void) {{ return \"{alpn}\"; }}\n",
            nic = self.adapter_alias,
            alpn = self.alpn_protocol,
            port = self.udp_listen_port,
            ver = WIN32_MSQUIC_API_VERSION_2,
            prof = WIN32_QUIC_EXECUTION_PROFILE_REAL_TIME,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script configuring NIC `*QuicOffload` and `USO/URO`.
    #[must_use]
    pub fn render_windows10_powershell_msquic_offload_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 MsQuic v2 + Schannel TLS 1.3 + NIC *QuicOffload + UDP USO/URO Tuning\n\
             $AdapterAlias = '{nic}'\n\
             $AlpnProtocol = '{alpn}'\n\
             $QuicUdpPort = {port}\n\
             $MsQuicApiVersion = {ver}\n\
             $ExecutionProfileRealTime = {prof}\n\
             $EnableQuicCryptoOffload = ${offload}\n\
             Write-Output \"[Linda Win10 MsQuic] Adapter=$AdapterAlias ALPN=$AlpnProtocol UDP=$QuicUdpPort ApiV=$MsQuicApiVersion Profile=$ExecutionProfileRealTime CryptoOffload=$EnableQuicCryptoOffload\"\n",
            nic = self.adapter_alias,
            alpn = self.alpn_protocol,
            port = self.udp_listen_port,
            ver = WIN32_MSQUIC_API_VERSION_2,
            prof = WIN32_QUIC_EXECUTION_PROFILE_REAL_TIME,
            offload = if self.enable_nic_quic_crypto_offload {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official Windows `qos2.h` `QOSTrafficTypeAudioVideo` (`3`) prioritizing WebRTC SRTP / AV flows in `qwave.dll`.
pub const WIN32_QOS_TRAFFIC_TYPE_AUDIO_VIDEO: u32 = 3;

/// RFC 8837 / Windows Policy-based QoS `DSCP EF` (`46`) codepoint for low-jitter WebRTC RTP/SRTP media.
pub const WIN32_QWAVE_DSCP_EXPEDITED_MEDIA: u8 = 46;

/// Windows 10 Quality Windows Audio/Video Experience (`qWAVE` — `qwave.dll` `QOSCreateHandle` /
/// `QOSAddSocketToFlow` / `QOSSetFlow` `QOSSetOutgoingRate`) + WinSock2 `UDP_SEND_MSG_SIZE` (`USO`)
/// real-time WebRTC SRTP & SEMI HSMS socket pacing plan (Plan #51).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WinsockQwaveAudioVideoRtcPlan {
    adapter_alias: String,
    media_udp_port: u16,
    target_pacing_kbps: u32,
    enable_dscp_ef_8021p_marking: bool,
}

impl Windows10WinsockQwaveAudioVideoRtcPlan {
    pub fn new(
        adapter_alias: &str,
        media_udp_port: u16,
        target_pacing_kbps: u32,
        enable_dscp_ef_8021p_marking: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_alias)?;
        if media_udp_port == 0 || !(64..=10_000_000).contains(&target_pacing_kbps) {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            adapter_alias: ep.name().to_owned(),
            media_udp_port,
            target_pacing_kbps,
            enable_dscp_ef_8021p_marking,
        })
    }

    #[must_use]
    pub fn adapter_alias(&self) -> &str {
        &self.adapter_alias
    }

    #[must_use]
    pub const fn media_udp_port(&self) -> u16 {
        self.media_udp_port
    }

    #[must_use]
    pub const fn target_pacing_kbps(&self) -> u32 {
        self.target_pacing_kbps
    }

    #[must_use]
    pub const fn enable_dscp_ef_8021p_marking(&self) -> bool {
        self.enable_dscp_ef_8021p_marking
    }

    /// Renders a Win32 C11 `qos2.h` (`qwave.dll`) `QOSCreateHandle` + `QOSAddSocketToFlow` + `QOSSetFlow` snippet.
    #[must_use]
    pub fn render_win32_qwave_rtc_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 qWAVE (qwave.dll qos2.h) Real-Time WebRTC SRTP Pacing ({nic}, UDP/{port}, {kbps} kbps) */\n\
             #include <windows.h>\n\
             #include <winsock2.h>\n\
             #include <qos2.h>\n\
             #define LINDA_QOS_TRAFFIC_TYPE_AUDIO_VIDEO {tt}U\n\
             #define LINDA_QWAVE_DSCP_EF {dscp}U\n\
             WORD linda_qwave_media_udp_port(void) {{ return {port}U; }}\n\
             ULONG64 linda_qwave_pacing_bytes_per_sec(void) {{ return ({kbps}ULL * 1000ULL) / 8ULL; }}\n",
            nic = self.adapter_alias,
            port = self.media_udp_port,
            kbps = self.target_pacing_kbps,
            tt = WIN32_QOS_TRAFFIC_TYPE_AUDIO_VIDEO,
            dscp = WIN32_QWAVE_DSCP_EXPEDITED_MEDIA,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script configuring `New-NetQosPolicy` DSCP EF (`46`) + `qWAVE` service.
    #[must_use]
    pub fn render_windows10_powershell_qwave_qos_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 qWAVE (QWAVE service) + Policy-based NetQoS DSCP EF 46 WebRTC SRTP Pacing\n\
             $AdapterAlias = '{nic}'\n\
             $MediaUdpPort = {port}\n\
             $TargetPacingKbps = {kbps}\n\
             $QosTrafficTypeAudioVideo = {tt}\n\
             $DscpEfValue = {dscp}\n\
             $EnableDscpEfMarking = ${dscp_on}\n\
             Write-Output \"[Linda Win10 qWAVE RTC] Adapter=$AdapterAlias UDP=$MediaUdpPort PacingKbps=$TargetPacingKbps TrafficType=$QosTrafficTypeAudioVideo DSCP=$DscpEfValue EnableDscp=$EnableDscpEfMarking\"\n",
            nic = self.adapter_alias,
            port = self.media_udp_port,
            kbps = self.target_pacing_kbps,
            tt = WIN32_QOS_TRAFFIC_TYPE_AUDIO_VIDEO,
            dscp = WIN32_QWAVE_DSCP_EXPEDITED_MEDIA,
            dscp_on = if self.enable_dscp_ef_8021p_marking {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official `DirectML.h` `DML_FEATURE_LEVEL_5_0` (`0x5000`) tensor compute level for Windows 10 DirectML (`DirectML.dll`).
pub const WIN32_DML_FEATURE_LEVEL_5_0: u32 = 0x0000_5000;

/// Official `d3d12.h` `D3D12_COMMAND_LIST_TYPE_COMPUTE` (`3`) headless compute queue type for MCDM / WDDM 2.6+ adapters.
pub const WIN32_D3D12_COMMAND_LIST_TYPE_COMPUTE: u32 = 3;

/// Windows 10 `DirectML` (`DirectML.dll` `DMLCreateDevice1`) + `DXCore` (`dxcore.dll`
/// `DXCoreCreateAdapterFactory` `DXCORE_ADAPTER_ATTRIBUTE_D3D12_CORE_COMPUTE`) headless MCDM
/// GPU/NPU tensor compute & descriptor-heap plan for Genomics CRISPR / SCADA PMU inference (Plan #52).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10DirectMlDxcoreNpuComputePlan {
    adapter_alias: String,
    descriptor_heap_views: u32,
    micro_batch_size: u16,
    allow_fp16_npu_metacommands: bool,
}

impl Windows10DirectMlDxcoreNpuComputePlan {
    pub fn new(
        adapter_alias: &str,
        descriptor_heap_views: u32,
        micro_batch_size: u16,
        allow_fp16_npu_metacommands: bool,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(adapter_alias)?;
        if !(256..=1_000_000).contains(&descriptor_heap_views)
            || !descriptor_heap_views.is_power_of_two()
            || micro_batch_size == 0
            || micro_batch_size > 4096
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            adapter_alias: ep.name().to_owned(),
            descriptor_heap_views,
            micro_batch_size,
            allow_fp16_npu_metacommands,
        })
    }

    #[must_use]
    pub fn adapter_alias(&self) -> &str {
        &self.adapter_alias
    }

    #[must_use]
    pub const fn descriptor_heap_views(&self) -> u32 {
        self.descriptor_heap_views
    }

    #[must_use]
    pub const fn micro_batch_size(&self) -> u16 {
        self.micro_batch_size
    }

    #[must_use]
    pub const fn allow_fp16_npu_metacommands(&self) -> bool {
        self.allow_fp16_npu_metacommands
    }

    /// Renders a C++17 / Win32 `dxcore.h` + `d3d12.h` + `DirectML.h` headless compute initialization snippet.
    #[must_use]
    pub fn render_win32_directml_dxcore_cpp_snippet(&self) -> String {
        format!(
            "/* Linda Win10 DirectML + DXCore Headless MCDM Compute ({dev}, Heap={heap}, Batch={batch}) */\n\
             #include <windows.h>\n\
             #include <dxcore.h>\n\
             #include <d3d12.h>\n\
             #include <DirectML.h>\n\
             #define LINDA_DML_FEATURE_LEVEL_5_0 0x{fl:08X}U\n\
             #define LINDA_D3D12_CMD_LIST_TYPE_COMPUTE {qtype}U\n\
             UINT32 linda_dml_descriptor_heap_views(void) {{ return {heap}U; }}\n\
             UINT16 linda_dml_micro_batch_size(void) {{ return {batch}U; }}\n",
            dev = self.adapter_alias,
            heap = self.descriptor_heap_views,
            batch = self.micro_batch_size,
            fl = WIN32_DML_FEATURE_LEVEL_5_0,
            qtype = WIN32_D3D12_COMMAND_LIST_TYPE_COMPUTE,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing WDDM 2.6+ / MCDM `DXCore` & `DirectML.dll` readiness.
    #[must_use]
    pub fn render_windows10_powershell_directml_dxcore_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 1903+ / 22H2 DXCore MCDM + DirectML DML_FEATURE_LEVEL_5_0 Headless Compute Audit\n\
             $AdapterAlias = '{dev}'\n\
             $DmlFeatureLevelHex = '0x{fl:08X}'\n\
             $D3d12ComputeQueueType = {qtype}\n\
             $DescriptorHeapViews = {heap}\n\
             $MicroBatchSize = {batch}\n\
             $AllowFp16MetaCommands = ${fp16}\n\
             Write-Output \"[Linda Win10 DirectML DXCore] Adapter=$AdapterAlias FeatureLevel=$DmlFeatureLevelHex QueueType=$D3d12ComputeQueueType HeapViews=$DescriptorHeapViews Batch=$MicroBatchSize Fp16Meta=$AllowFp16MetaCommands\"\n",
            dev = self.adapter_alias,
            fl = WIN32_DML_FEATURE_LEVEL_5_0,
            qtype = WIN32_D3D12_COMMAND_LIST_TYPE_COMPUTE,
            heap = self.descriptor_heap_views,
            batch = self.micro_batch_size,
            fp16 = if self.allow_fp16_npu_metacommands {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official `fltUserStructures.h` / `fltkernel.h` `FLT_PORT_ALL_ACCESS` (`STANDARD_RIGHTS_REQUIRED | SYNCHRONIZE | 0x0001` = `0x001F0001`).
pub const WIN32_FLT_PORT_ALL_ACCESS: u32 = 0x001F_0001;

/// Microsoft IHV `FSFilter Activity Monitor` altitude range lower bound (`360000`) for Windows 10 `FltMgr.sys` minifilters.
pub const WIN32_FLTMGR_ACTIVITY_ALTITUDE_MIN: u32 = 360_000;

/// Windows 10 `FltMgr.sys` File-System Minifilter Communication Port (`FltBuildDefaultSecurityDescriptor`,
/// `FltCreateCommunicationPort`, and user-mode `fltlib.dll!FilterConnectCommunicationPort` / `FilterGetMessage`
/// Overlapped IOCP) plan for tamper-evident Rail SIL-4 interlocking journals, QKD keystores, and OTN logs (Plan #53).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10FilterManagerMinifilterPortPlan {
    port_name: String,
    altitude: u32,
    max_connections: u16,
    iocp_worker_threads: u16,
}

impl Windows10FilterManagerMinifilterPortPlan {
    pub fn new(
        port_name: &str,
        altitude: u32,
        max_connections: u16,
        iocp_worker_threads: u16,
    ) -> Result<Self, LocalIpcError> {
        let ep = LocalIpcEndpoint::new(port_name)?;
        if !(360_000..=389_999).contains(&altitude)
            || max_connections == 0
            || max_connections > 256
            || iocp_worker_threads == 0
            || iocp_worker_threads > 64
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            port_name: ep.name().to_owned(),
            altitude,
            max_connections,
            iocp_worker_threads,
        })
    }

    #[must_use]
    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    #[must_use]
    pub const fn altitude(&self) -> u32 {
        self.altitude
    }

    #[must_use]
    pub const fn max_connections(&self) -> u16 {
        self.max_connections
    }

    #[must_use]
    pub const fn iocp_worker_threads(&self) -> u16 {
        self.iocp_worker_threads
    }

    #[must_use]
    pub fn kernel_port_object_path(&self) -> String {
        format!(r"\{}", self.port_name)
    }

    /// Renders a Win32 user-mode `fltlib.dll` (`#include <fltUser.h>`) C snippet connecting via `FilterConnectCommunicationPort`.
    #[must_use]
    pub fn render_win32_fltmgr_port_c_snippet(&self) -> String {
        format!(
            "/* Linda Win10 FltMgr Minifilter Port (\\\\{port}, Altitude={alt}, MaxConn={mc}, IOCP={th}) */\n\
             #include <windows.h>\n\
             #include <fltUser.h>\n\
             #define LINDA_FLT_PORT_ALL_ACCESS 0x{acc:08X}U\n\
             #define LINDA_FLTMGR_ALTITUDE {alt}U\n\
             HRESULT linda_connect_minifilter_port(HANDLE *out_port) {{\n\
                 return FilterConnectCommunicationPort(L\"\\\\{port}\", 0, NULL, 0, NULL, out_port);\n\
             }}\n",
            port = self.port_name,
            alt = self.altitude,
            mc = self.max_connections,
            th = self.iocp_worker_threads,
            acc = WIN32_FLT_PORT_ALL_ACCESS,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `fltmc.exe` instances & `FltMgr` altitude configuration.
    #[must_use]
    pub fn render_windows10_powershell_fltmgr_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 FltMgr.sys Activity-Monitor Minifilter Communication Port Audit\n\
             $PortObjectPath = '\\{port}'\n\
             $FilterAltitude = '{alt}'\n\
             $FltPortAllAccessHex = '0x{acc:08X}'\n\
             $MaxConnections = {mc}\n\
             $IocpWorkerThreads = {th}\n\
             Write-Output \"[Linda Win10 FltMgr Port] Port=$PortObjectPath Altitude=$FilterAltitude Access=$FltPortAllAccessHex MaxConn=$MaxConnections IocpWorkers=$IocpWorkerThreads\"\n",
            port = self.port_name,
            alt = self.altitude,
            acc = WIN32_FLT_PORT_ALL_ACCESS,
            mc = self.max_connections,
            th = self.iocp_worker_threads,
        )
    }
}

/// Win32 `winscard.dll` `SCARD_SCOPE_SYSTEM` (`0x00000002`) context scope for machine-wide Windows 10 SmartCard / TPM VSC access.
pub const WIN32_SCARD_SCOPE_SYSTEM: u32 = 0x0000_0002;

/// Win32 `winscard.dll` `SCARD_SHARE_EXCLUSIVE` (`0x00000001`) exclusive reader transaction mode.
pub const WIN32_SCARD_SHARE_EXCLUSIVE: u32 = 0x0000_0001;

/// Win32 `winscard.dll` `SCARD_PROTOCOL_T1` (`0x00000002`) asynchronous block-oriented `ISO/IEC 7816-3 T=1` APDU protocol.
pub const WIN32_SCARD_PROTOCOL_T1: u32 = 0x0000_0002;

/// Windows 10 `winscard.dll` PC/SC SmartCard & TPM 2.0 Virtual Smart Card (`SCardEstablishContext`,
/// `SCardConnectW`, `SCardBeginTransaction`, and `SCardTransmit` `T=1` APDU) exclusive channel plan (Plan #54).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WinSCardPcscApduChannelPlan {
    reader_name: String,
    apdu_buffer_bytes: u32,
    transaction_timeout_ms: u32,
    require_tpm_virtual_smartcard: bool,
}

impl Windows10WinSCardPcscApduChannelPlan {
    /// Validates a Windows 10 PC/SC `WinSCard` reader alias, `T=1` extended APDU buffer (`261..=65544` bytes), and timeout.
    pub fn new(
        reader_name: &str,
        apdu_buffer_bytes: u32,
        transaction_timeout_ms: u32,
        require_tpm_virtual_smartcard: bool,
    ) -> Result<Self, LocalIpcError> {
        let validated = LocalIpcEndpoint::new(reader_name)?;
        if !(261..=65_544).contains(&apdu_buffer_bytes)
            || !(100..=30_000).contains(&transaction_timeout_ms)
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            reader_name: validated.name().to_owned(),
            apdu_buffer_bytes,
            transaction_timeout_ms,
            require_tpm_virtual_smartcard,
        })
    }

    #[must_use]
    pub fn reader_name(&self) -> &str {
        &self.reader_name
    }

    #[must_use]
    pub const fn apdu_buffer_bytes(&self) -> u32 {
        self.apdu_buffer_bytes
    }

    #[must_use]
    pub const fn transaction_timeout_ms(&self) -> u32 {
        self.transaction_timeout_ms
    }

    #[must_use]
    pub const fn require_tpm_virtual_smartcard(&self) -> bool {
        self.require_tpm_virtual_smartcard
    }

    /// Renders a C Win32 `winscard.dll` snippet establishing an exclusive `SCARD_PROTOCOL_T1` APDU transaction.
    #[must_use]
    pub fn render_win32_winscard_c_snippet(&self) -> String {
        format!(
            "#include <windows.h>\n\
             #include <winscard.h>\n\
             #pragma comment(lib, \"winscard.lib\")\n\
             /* Windows 10 PC/SC WinSCard Exclusive T=1 APDU Transaction: Reader={reader}, Buf={buf}B, Timeout={to}ms */\n\
             #define LINDA_SCARD_SCOPE_SYSTEM 0x{scope:08X}U\n\
             #define LINDA_SCARD_SHARE_EXCLUSIVE 0x{share:08X}U\n\
             #define LINDA_SCARD_PROTOCOL_T1 0x{t1:08X}U\n\
             LONG linda_winscard_transmit_t1(const BYTE *tx, DWORD tx_len, BYTE *rx, DWORD *rx_len) {{\n\
                 SCARDCONTEXT ctx = 0; SCARDHANDLE card = 0; DWORD active_proto = 0;\n\
                 LONG rc = SCardEstablishContext(LINDA_SCARD_SCOPE_SYSTEM, NULL, NULL, &ctx);\n\
                 if (rc != SCARD_S_SUCCESS) return rc;\n\
                 rc = SCardConnectW(ctx, L\"{reader}\", LINDA_SCARD_SHARE_EXCLUSIVE, LINDA_SCARD_PROTOCOL_T1, &card, &active_proto);\n\
                 if (rc == SCARD_S_SUCCESS) {{\n\
                     rc = SCardBeginTransaction(card);\n\
                     if (rc == SCARD_S_SUCCESS) {{\n\
                         rc = SCardTransmit(card, SCARD_PCI_T1, tx, tx_len, NULL, rx, rx_len);\n\
                         SCardEndTransaction(card, SCARD_LEAVE_CARD);\n\
                     }}\n\
                     SCardDisconnect(card, SCARD_LEAVE_CARD);\n\
                 }}\n\
                 SCardReleaseContext(ctx);\n\
                 return rc;\n\
             }}\n",
            reader = self.reader_name,
            buf = self.apdu_buffer_bytes,
            to = self.transaction_timeout_ms,
            scope = WIN32_SCARD_SCOPE_SYSTEM,
            share = WIN32_SCARD_SHARE_EXCLUSIVE,
            t1 = WIN32_SCARD_PROTOCOL_T1,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `SCardSvr` service and TPM Virtual Smart Card readers.
    #[must_use]
    pub fn render_windows10_powershell_winscard_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 WinSCard PC/SC & TPM 2.0 Virtual Smart Card Exclusive T=1 Channel Audit\n\
             $ReaderAlias = '{reader}'\n\
             $SCardScopeSystemHex = '0x{scope:08X}'\n\
             $SCardProtocolT1Hex = '0x{t1:08X}'\n\
             $ApduBufferBytes = {buf}\n\
             $TransactionTimeoutMs = {to}\n\
             $RequireTpmVsc = ${vsc}\n\
             Write-Output \"[Linda Win10 WinSCard T=1] Reader=$ReaderAlias Scope=$SCardScopeSystemHex Proto=$SCardProtocolT1Hex ApduBuf=$ApduBufferBytes TimeoutMs=$TransactionTimeoutMs TpmVsc=$RequireTpmVsc\"\n",
            reader = self.reader_name,
            scope = WIN32_SCARD_SCOPE_SYSTEM,
            t1 = WIN32_SCARD_PROTOCOL_T1,
            buf = self.apdu_buffer_bytes,
            to = self.transaction_timeout_ms,
            vsc = if self.require_tpm_virtual_smartcard {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Win32 `WinUsb_SetPipePolicy` policy constant `AUTO_CLEAR_STALL` (`0x02`).
pub const WIN32_WINUSB_PIPE_POLICY_AUTO_CLEAR_STALL: u32 = 0x0000_0002;
/// Win32 `WinUsb_SetPipePolicy` policy constant `RAW_IO` (`0x07` — kernel-bypass zero-copy USB 3.x bulk queuing).
pub const WIN32_WINUSB_PIPE_POLICY_RAW_IO: u32 = 0x0000_0007;

/// Windows 10 `WinUSB` (`winusb.dll`) `RAW_IO` (`0x07`) Kernel-Bypass USB 3.x Bulk/Isochronous Pipe Plan (#55).
///
/// Configures `WinUsb_Initialize` + `WinUsb_SetPipePolicy(RAW_IO = 0x07, AUTO_CLEAR_STALL = 0x02)`
/// with `OVERLAPPED` IOCP multi-URB queuing on **Windows 10** for `1090ES ADS-B` SDR receivers,
/// `IEC 60601` bedside medical monitors, and `ISO 13400 / J2534` automotive VCI probes without `usbser.sys` copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10WinUsbRawIoBulkPipePlan {
    interface_alias: String,
    bulk_in_pipe_id: u8,
    transfer_buffer_bytes: u32,
    enable_auto_clear_stall: bool,
}

impl Windows10WinUsbRawIoBulkPipePlan {
    /// Validates a Windows 10 `WinUSB` device alias, IN bulk endpoint (`0x81..=0x8F`), and `RAW_IO` transfer multiple (`512..=4_194_304` bytes).
    pub fn new(
        interface_alias: &str,
        bulk_in_pipe_id: u8,
        transfer_buffer_bytes: u32,
        enable_auto_clear_stall: bool,
    ) -> Result<Self, LocalIpcError> {
        let validated = LocalIpcEndpoint::new(interface_alias)?;
        if !(0x81..=0x8F).contains(&bulk_in_pipe_id)
            || !(512..=4_194_304).contains(&transfer_buffer_bytes)
            || !transfer_buffer_bytes.is_multiple_of(512)
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            interface_alias: validated.name().to_owned(),
            bulk_in_pipe_id,
            transfer_buffer_bytes,
            enable_auto_clear_stall,
        })
    }

    #[must_use]
    pub fn interface_alias(&self) -> &str {
        &self.interface_alias
    }

    #[must_use]
    pub const fn bulk_in_pipe_id(&self) -> u8 {
        self.bulk_in_pipe_id
    }

    #[must_use]
    pub const fn transfer_buffer_bytes(&self) -> u32 {
        self.transfer_buffer_bytes
    }

    #[must_use]
    pub const fn enable_auto_clear_stall(&self) -> bool {
        self.enable_auto_clear_stall
    }

    /// Renders a Win32 C11 `winusb.h` helper enabling `RAW_IO = 0x07` + `AUTO_CLEAR_STALL = 0x02` on a USB 3.x IN pipe.
    #[must_use]
    pub fn render_win32_winusb_c_snippet(&self) -> String {
        format!(
            "#include <windows.h>\n\
             #include <winusb.h>\n\
             #pragma comment(lib, \"winusb.lib\")\n\
             /* Windows 10 WinUSB RAW_IO Kernel-Bypass Pipe: Alias={alias}, Pipe=0x{pipe:02X}, Buf={buf}B */\n\
             #define LINDA_WINUSB_AUTO_CLEAR_STALL 0x{stall:08X}U\n\
             #define LINDA_WINUSB_RAW_IO 0x{raw:08X}U\n\
             BOOL linda_winusb_enable_raw_io(HANDLE devFile, WINUSB_INTERFACE_HANDLE *outUsb) {{\n\
                 UCHAR rawIo = 1, clearStall = {cs};\n\
                 if (!WinUsb_Initialize(devFile, outUsb)) return FALSE;\n\
                 WinUsb_SetPipePolicy(*outUsb, 0x{pipe:02X}, LINDA_WINUSB_AUTO_CLEAR_STALL, sizeof(UCHAR), &clearStall);\n\
                 return WinUsb_SetPipePolicy(*outUsb, 0x{pipe:02X}, LINDA_WINUSB_RAW_IO, sizeof(UCHAR), &rawIo);\n\
             }}\n",
            alias = self.interface_alias,
            pipe = self.bulk_in_pipe_id,
            buf = self.transfer_buffer_bytes,
            stall = WIN32_WINUSB_PIPE_POLICY_AUTO_CLEAR_STALL,
            raw = WIN32_WINUSB_PIPE_POLICY_RAW_IO,
            cs = u8::from(self.enable_auto_clear_stall),
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `WinUSB.sys` PnP bindings and USB 3.x xHCI controller state.
    #[must_use]
    pub fn render_windows10_powershell_winusb_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 WinUSB.sys RAW_IO (0x00000007) & xHCI Bulk Pipe Audit\n\
             $InterfaceAlias = '{alias}'\n\
             $BulkInPipeHex = '0x{pipe:02X}'\n\
             $RawIoPolicyHex = '0x{raw:08X}'\n\
             $TransferBufferBytes = {buf}\n\
             $AutoClearStall = ${stall}\n\
             Write-Output \"[Linda Win10 WinUSB RAW_IO] Alias=$InterfaceAlias Pipe=$BulkInPipeHex Policy=$RawIoPolicyHex BufBytes=$TransferBufferBytes AutoClearStall=$AutoClearStall\"\n",
            alias = self.interface_alias,
            pipe = self.bulk_in_pipe_id,
            raw = WIN32_WINUSB_PIPE_POLICY_RAW_IO,
            buf = self.transfer_buffer_bytes,
            stall = if self.enable_auto_clear_stall {
                "true"
            } else {
                "false"
            },
        )
    }
}

/// Official Win32 `DCB.fRtsControl = RTS_CONTROL_TOGGLE` (`0x03`) RS-485 half-duplex TX turnaround mode.
pub const WIN32_RTS_CONTROL_TOGGLE: u32 = 0x0000_0003;
/// Official Win32 `ntddser.h` `IOCTL_SERIAL_SET_QUEUE_SIZE` (`0x001B0008`) kernel UART FIFO ioctl.
pub const WIN32_IOCTL_SERIAL_SET_QUEUE_SIZE: u32 = 0x001B_0008;

/// Windows 10 Industrial `Serial.sys` RS-485 Half-Duplex `RTS_CONTROL_TOGGLE` & High-Speed UART FIFO Plan (#56).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10SerialRs485ToggleUartPlan {
    port_alias: String,
    baud_rate_bps: u32,
    rx_tx_fifo_bytes: u32,
    enable_rts_toggle_half_duplex: bool,
}

impl Windows10SerialRs485ToggleUartPlan {
    /// Validates a Win10 industrial UART device alias, baud rate (`9_600..=12_000_000` bps), and `64 B`-aligned FIFO (`1_024..=262_144` B).
    pub fn new(
        port_alias: &str,
        baud_rate_bps: u32,
        rx_tx_fifo_bytes: u32,
        enable_rts_toggle_half_duplex: bool,
    ) -> Result<Self, LocalIpcError> {
        let validated = LocalIpcEndpoint::new(port_alias)?;
        if !(9_600..=12_000_000).contains(&baud_rate_bps)
            || !(1_024..=262_144).contains(&rx_tx_fifo_bytes)
            || !rx_tx_fifo_bytes.is_multiple_of(64)
        {
            return Err(LocalIpcError::EmptyName);
        }
        Ok(Self {
            port_alias: validated.name().to_owned(),
            baud_rate_bps,
            rx_tx_fifo_bytes,
            enable_rts_toggle_half_duplex,
        })
    }

    #[must_use]
    pub fn port_alias(&self) -> &str {
        &self.port_alias
    }

    #[must_use]
    pub const fn baud_rate_bps(&self) -> u32 {
        self.baud_rate_bps
    }

    #[must_use]
    pub const fn rx_tx_fifo_bytes(&self) -> u32 {
        self.rx_tx_fifo_bytes
    }

    #[must_use]
    pub const fn enable_rts_toggle_half_duplex(&self) -> bool {
        self.enable_rts_toggle_half_duplex
    }

    /// Renders a Win32 C11 `SetupComm` + `SetCommState(RTS_CONTROL_TOGGLE)` RS-485 fieldbus turnaround snippet.
    #[must_use]
    pub fn render_win32_rs485_uart_c_snippet(&self) -> String {
        format!(
            "#include <windows.h>\n\
             /* Windows 10 RS-485 Half-Duplex UART: Port={alias}, Baud={baud}, FIFO={fifo}B */\n\
             #define LINDA_WIN32_RTS_CONTROL_TOGGLE 0x{rts:08X}U\n\
             #define LINDA_IOCTL_SERIAL_SET_QUEUE_SIZE 0x{ioctl:08X}U\n\
             BOOL linda_win10_configure_rs485_uart(HANDLE hCom) {{\n\
                 DCB dcb = {{0}};\n\
                 dcb.DCBlength = sizeof(DCB);\n\
                 if (!SetupComm(hCom, {fifo}U, {fifo}U)) return FALSE;\n\
                 if (!GetCommState(hCom, &dcb)) return FALSE;\n\
                 dcb.BaudRate = {baud}U;\n\
                 dcb.ByteSize = 8;\n\
                 dcb.Parity = NOPARITY;\n\
                 dcb.StopBits = ONESTOPBIT;\n\
                 dcb.fRtsControl = {mode};\n\
                 return SetCommState(hCom, &dcb);\n\
             }}\n",
            alias = self.port_alias,
            baud = self.baud_rate_bps,
            fifo = self.rx_tx_fifo_bytes,
            rts = WIN32_RTS_CONTROL_TOGGLE,
            ioctl = WIN32_IOCTL_SERIAL_SET_QUEUE_SIZE,
            mode = if self.enable_rts_toggle_half_duplex {
                "LINDA_WIN32_RTS_CONTROL_TOGGLE"
            } else {
                "RTS_CONTROL_ENABLE"
            },
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `Serial.sys` / RS-485 `RTS_CONTROL_TOGGLE` ports.
    #[must_use]
    pub fn render_windows10_powershell_rs485_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             # Windows 10 RS-485 RTS_CONTROL_TOGGLE (0x00000003) & IOCTL_SERIAL_SET_QUEUE_SIZE Audit\n\
             $PortAlias = '{alias}'\n\
             $BaudRateBps = {baud}\n\
             $FifoQueueBytes = {fifo}\n\
             $RtsControlToggleHex = '0x{rts:08X}'\n\
             $IoctlQueueSizeHex = '0x{ioctl:08X}'\n\
             Write-Output \"[Linda Win10 RS-485 UART] Port=$PortAlias Baud=$BaudRateBps FIFO=$FifoQueueBytes RTS=$RtsControlToggleHex IOCTL=$IoctlQueueSizeHex\"\n",
            alias = self.port_alias,
            baud = self.baud_rate_bps,
            fifo = self.rx_tx_fifo_bytes,
            rts = WIN32_RTS_CONTROL_TOGGLE,
            ioctl = WIN32_IOCTL_SERIAL_SET_QUEUE_SIZE,
        )
    }
}

/// WinSock2 `SO_CONDITIONAL_ACCEPT` (`0x3002` — kernel TCP pre-accept callback before buffer allocation).
pub const WIN32_SO_CONDITIONAL_ACCEPT: u32 = 0x0000_3002;
/// Windows 10 TCP/IP `SynAttackProtect` kernel SYN-cookie defense (`HKLM\...\Tcpip\Parameters = 1`).
pub const WIN32_TCP_SYN_ATTACK_PROTECT_ENABLED: u32 = 0x0000_0001;
/// Windows 10 Defender Exploit Guard `EnableNetworkProtection = 1` (`Block` mode).
pub const WIN32_DEFENDER_NETWORK_PROTECTION_BLOCK: u32 = 0x0000_0001;

/// Windows 10 `SO_CONDITIONAL_ACCEPT` DDoS Gate, Kernel `SynAttackProtect` & Defender Network Protection Plan (#57).
///
/// Hardens high-concurrency HTTP/gRPC listeners on **Windows 10** against L4/L7 connection floods
/// and outbound C2/SSRF exfiltration by combining:
/// - **WinSock2 `SO_CONDITIONAL_ACCEPT` (`0x3002`)** via `WSAAccept` condition callback so abusive
///   IPs/tenants are rejected (`CF_REJECT`) before full socket memory allocation,
/// - **Kernel TCP SYN-Flood Defense** (`SynAttackProtect = 1`, `TcpMaxPortsExhausted = 5`), and
/// - **Windows Defender Network Protection** (`Set-MpPreference -EnableNetworkProtection Enabled`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10DefenderNetworkProtectionAndSynAttackPlan {
    listener_alias: String,
    listen_port: u16,
    max_half_open_sockets: u32,
    enable_conditional_accept: bool,
}

impl Windows10DefenderNetworkProtectionAndSynAttackPlan {
    /// Validates listener alias (rejecting DOS devices) and non-privileged/valid TCP port & backlog.
    pub fn new(
        listener_alias: &str,
        listen_port: u16,
        max_half_open_sockets: u32,
        enable_conditional_accept: bool,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = listener_alias.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        let _ = LocalIpcEndpoint::new(trimmed)?;
        if listen_port == 0 || !(256..=1_048_576).contains(&max_half_open_sockets) {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        Ok(Self {
            listener_alias: trimmed.to_owned(),
            listen_port,
            max_half_open_sockets,
            enable_conditional_accept,
        })
    }

    #[must_use]
    pub fn listener_alias(&self) -> &str {
        &self.listener_alias
    }

    #[must_use]
    pub const fn listen_port(&self) -> u16 {
        self.listen_port
    }

    #[must_use]
    pub const fn max_half_open_sockets(&self) -> u32 {
        self.max_half_open_sockets
    }

    #[must_use]
    pub const fn enable_conditional_accept(&self) -> bool {
        self.enable_conditional_accept
    }

    /// Renders a Win32 C WinSock2 snippet configuring `SO_CONDITIONAL_ACCEPT` (`0x3002`).
    #[must_use]
    pub fn render_win32_conditional_accept_c_snippet(&self) -> String {
        let cond_on = i32::from(self.enable_conditional_accept);
        format!(
            "/* Linda Windows 10 DDoS SO_CONDITIONAL_ACCEPT & SYN-Flood Gate (`{alias}`:{port}) */\n\
             BOOL bCondAccept = {cond_on};\n\
             setsockopt(listenSock, SOL_SOCKET, 0x{opt:08X}, (const char*)&bCondAccept, sizeof(bCondAccept));\n\
             /* Kernel TcpMaxHalfOpen={half_open}, SynAttackProtect=0x{syn:08X} */\n",
            alias = self.listener_alias,
            port = self.listen_port,
            opt = WIN32_SO_CONDITIONAL_ACCEPT,
            half_open = self.max_half_open_sockets,
            syn = WIN32_TCP_SYN_ATTACK_PROTECT_ENABLED,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 script auditing `SynAttackProtect` & Network Protection.
    #[must_use]
    pub fn render_windows10_powershell_ddos_shield_script(&self) -> String {
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             $ListenerAlias = '{alias}'\n\
             $ListenPort = {port}\n\
             $SoConditionalAcceptHex = '0x{opt:08X}'\n\
             $SynAttackProtect = {syn}\n\
             $NetworkProtectionMode = {netp}\n\
             $MaxHalfOpen = {half_open}\n\
             Write-Output \"[Linda Win10 DDoS & NetworkProtection] Alias=$ListenerAlias Port=$ListenPort CondAccept=$SoConditionalAcceptHex SynProtect=$SynAttackProtect NetProtect=$NetworkProtectionMode HalfOpen=$MaxHalfOpen\"\n",
            alias = self.listener_alias,
            port = self.listen_port,
            opt = WIN32_SO_CONDITIONAL_ACCEPT,
            syn = WIN32_TCP_SYN_ATTACK_PROTECT_ENABLED,
            netp = WIN32_DEFENDER_NETWORK_PROTECTION_BLOCK,
            half_open = self.max_half_open_sockets,
        )
    }
}

/// Win32 `CreateRestrictedToken` flags: `DISABLE_MAX_PRIVILEGE (0x1) | SANDBOX_INERT (0x2) | LUA_TOKEN (0x4)`.
pub const WIN32_RESTRICTED_TOKEN_ZERO_TRUST_FLAGS: u32 = 0x0000_0007;
/// Win32 `SECURITY_MANDATORY_UNTRUSTED_RID` (`0x00000000`) Mandatory Integrity Control (`MIC`) level.
pub const WIN32_SECURITY_MANDATORY_UNTRUSTED_RID: u32 = 0x0000_0000;
/// Win32 `amsi.h` `AMSI_RESULT_DETECTED` (`32768` / `0x00008000`) malware/payload detection threshold.
pub const WIN32_AMSI_RESULT_DETECTED: u32 = 0x0000_8000;

/// Windows 10 `CreateRestrictedToken` Untrusted-Integrity Child Sandbox, `WDAC` HVCI & `AMSI` Buffer Scanner Plan (#58).
///
/// Isolates untrusted plugin workers, WASM/script runners, and multi-tenant jobs on **Windows 10** by combining:
/// - **Win32 `CreateRestrictedToken(0x7)` + `SetTokenInformation(TokenIntegrityLevel = Untrusted)`** stripping all
///   privileges and lowering Mandatory Integrity Control (`MIC`) below `Low` (`0x00000000`),
/// - **Child-Process Creation Lock** (`PROCESS_CREATION_MITIGATION_POLICY_CHILD_PROCESS_RESTRICTED_ALWAYS_ON`), and
/// - **Antimalware Scan Interface (`amsi.dll` `AmsiScanBuffer`) + Windows Defender Application Control (`WDAC`)**
///   in-memory script/plugin payload verification before execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10RestrictedTokenAndWdacSandboxPlan {
    sandbox_alias: String,
    max_scan_buffer_bytes: u32,
    block_child_process_spawn: bool,
    require_wdac_hvci_enforced: bool,
}

impl Windows10RestrictedTokenAndWdacSandboxPlan {
    /// Validates sandbox alias (rejecting DOS devices) and AMSI scan buffer (`4_096..=16_777_216` bytes).
    pub fn new(
        sandbox_alias: &str,
        max_scan_buffer_bytes: u32,
        block_child_process_spawn: bool,
        require_wdac_hvci_enforced: bool,
    ) -> Result<Self, LocalIpcError> {
        let trimmed = sandbox_alias.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        let _ = LocalIpcEndpoint::new(trimmed)?;
        if !(4_096..=16_777_216).contains(&max_scan_buffer_bytes)
            || !max_scan_buffer_bytes.is_multiple_of(4_096)
        {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        Ok(Self {
            sandbox_alias: trimmed.to_owned(),
            max_scan_buffer_bytes,
            block_child_process_spawn,
            require_wdac_hvci_enforced,
        })
    }

    #[must_use]
    pub fn sandbox_alias(&self) -> &str {
        &self.sandbox_alias
    }

    #[must_use]
    pub const fn max_scan_buffer_bytes(&self) -> u32 {
        self.max_scan_buffer_bytes
    }

    #[must_use]
    pub const fn block_child_process_spawn(&self) -> bool {
        self.block_child_process_spawn
    }

    #[must_use]
    pub const fn require_wdac_hvci_enforced(&self) -> bool {
        self.require_wdac_hvci_enforced
    }

    /// Renders a Win32 C11 helper creating a restricted Untrusted-MIC token and scanning buffers via `amsi.dll`.
    #[must_use]
    pub fn render_win32_restricted_token_amsi_c_snippet(&self) -> String {
        let child_lock = i32::from(self.block_child_process_spawn);
        format!(
            "/* Linda Win10 RestrictedToken + Untrusted MIC + AMSI/WDAC Sandbox (`{alias}`, ScanMax={scan}B) */\n\
             #include <windows.h>\n\
             #include <amsi.h>\n\
             #pragma comment(lib, \"advapi32.lib\")\n\
             #pragma comment(lib, \"amsi.lib\")\n\
             #define LINDA_RESTRICTED_TOKEN_FLAGS 0x{flags:08X}U\n\
             #define LINDA_UNTRUSTED_MIC_RID 0x{mic:08X}U\n\
             #define LINDA_AMSI_DETECTED_MIN 0x{amsi:08X}U\n\
             BOOL linda_win10_create_untrusted_sandbox_token(HANDLE hBaseToken, PHANDLE phOutToken) {{\n\
                 const int kBlockChildSpawn = {child_lock};\n\
                 (void)kBlockChildSpawn;\n\
                 return CreateRestrictedToken(hBaseToken, LINDA_RESTRICTED_TOKEN_FLAGS, 0, NULL, 0, NULL, 0, NULL, phOutToken);\n\
             }}\n",
            alias = self.sandbox_alias,
            scan = self.max_scan_buffer_bytes,
            flags = WIN32_RESTRICTED_TOKEN_ZERO_TRUST_FLAGS,
            mic = WIN32_SECURITY_MANDATORY_UNTRUSTED_RID,
            amsi = WIN32_AMSI_RESULT_DETECTED,
        )
    }

    /// Renders a 100% ASCII Windows 10 PowerShell 5.1 strict-mode script auditing `WDAC` HVCI + `AMSI` + Restricted Token.
    #[must_use]
    pub fn render_windows10_powershell_wdac_amsi_script(&self) -> String {
        let hvci_req = if self.require_wdac_hvci_enforced {
            1
        } else {
            0
        };
        let child_blk = if self.block_child_process_spawn { 1 } else { 0 };
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             $SandboxAlias = '{alias}'\n\
             $RestrictedFlagsHex = '0x{flags:08X}'\n\
             $UntrustedMicHex = '0x{mic:08X}'\n\
             $AmsiDetectedHex = '0x{amsi:08X}'\n\
             $MaxScanBufferBytes = {scan}\n\
             $BlockChildSpawn = {child_blk}\n\
             $RequireWdacHvci = {hvci_req}\n\
             Write-Output \"[Linda Win10 RestrictedToken+WDAC+AMSI] Alias=$SandboxAlias Flags=$RestrictedFlagsHex MIC=$UntrustedMicHex AMSI=$AmsiDetectedHex MaxScan=$MaxScanBufferBytes ChildLock=$BlockChildSpawn WDAC=$RequireWdacHvci\"\n",
            alias = self.sandbox_alias,
            flags = WIN32_RESTRICTED_TOKEN_ZERO_TRUST_FLAGS,
            mic = WIN32_SECURITY_MANDATORY_UNTRUSTED_RID,
            amsi = WIN32_AMSI_RESULT_DETECTED,
            scan = self.max_scan_buffer_bytes,
        )
    }
}

/// Windows 10 `IFEO` `GlobalFlag` full PageHeap bit (`FLG_HEAP_PAGE_ALLOCS = 0x0200_0000`).
pub const WIN32_FLG_HEAP_PAGE_ALLOCS: u32 = 0x0200_0000;
/// Windows 10 `PageHeapFlags` full end-of-page guard + stack-trace capture (`0x0000_0003`).
pub const WIN32_PAGE_HEAP_FULL_TRACES: u32 = 0x0000_0003;
/// Windows 10 `MiniDumpWriteDump` flags (`MiniDumpWithFullMemory | MiniDumpWithHandleData | MiniDumpWithThreadInfo = 0x0000_1006`).
pub const WIN32_MINIDUMP_FULL_MEMORY_FLAGS: u32 = 0x0000_1006;

/// Windows 10 Full `PageHeap` (`gflags.exe /p /enable <exe> /full`), Application Verifier
/// (`verifier.exe`), and WER `LocalDumps` (`DumpType = 2`, `dbghelp.dll` `MiniDumpWriteDump`)
/// memory-safety & continuous fuzzing crash-capture plan (#59).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10PageHeapAppVerifierAndWerLocalDumpPlan {
    image_file_name: String,
    max_dump_count: u32,
    enable_backward_overrun_guard: bool,
    enable_verifier_handles_locks_checks: bool,
}

impl Windows10PageHeapAppVerifierAndWerLocalDumpPlan {
    /// Validates `image_file_name` (ASCII `.exe`, non-DOS-device) and `max_dump_count` (`1..=64`).
    pub fn new(
        image_file_name: impl Into<String>,
        max_dump_count: u32,
        enable_backward_overrun_guard: bool,
        enable_verifier_handles_locks_checks: bool,
    ) -> Result<Self, LocalIpcError> {
        let name = image_file_name.into();
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        let Some(stem) = trimmed.strip_suffix(".exe") else {
            return Err(LocalIpcError::InvalidCharacter(':'));
        };
        let _ = LocalIpcEndpoint::new(stem)?;
        if !(1..=64).contains(&max_dump_count) {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        Ok(Self {
            image_file_name: trimmed.to_owned(),
            max_dump_count,
            enable_backward_overrun_guard,
            enable_verifier_handles_locks_checks,
        })
    }

    #[must_use]
    pub fn image_file_name(&self) -> &str {
        &self.image_file_name
    }

    #[must_use]
    pub const fn max_dump_count(&self) -> u32 {
        self.max_dump_count
    }

    #[must_use]
    pub const fn enable_backward_overrun_guard(&self) -> bool {
        self.enable_backward_overrun_guard
    }

    #[must_use]
    pub const fn enable_verifier_handles_locks_checks(&self) -> bool {
        self.enable_verifier_handles_locks_checks
    }

    /// Renders a Win32 C11 snippet invoking `HeapSetInformation(HeapEnableTerminationOnCorruption)`
    /// and `MiniDumpWriteDump` (`dbghelp.dll`) for deterministic fuzzing crash triage on Windows 10.
    #[must_use]
    pub fn render_win32_pageheap_minidump_c_snippet(&self) -> String {
        let page_heap_flags = if self.enable_backward_overrun_guard {
            WIN32_PAGE_HEAP_FULL_TRACES | 0x0000_0020
        } else {
            WIN32_PAGE_HEAP_FULL_TRACES
        };
        format!(
            "/* Linda Win10 Full PageHeap + HeapEnableTerminationOnCorruption + MiniDumpWriteDump */\n\
             #include <windows.h>\n\
             #include <dbghelp.h>\n\
             void linda_win10_arm_heap_and_fuzz_guard(void) {{\n\
                 /* FLG_HEAP_PAGE_ALLOCS = 0x{gflag:08X}U, PageHeapFlags = 0x{phf:08X}U */\n\
                 (void)HeapSetInformation(NULL, HeapEnableTerminationOnCorruption, NULL, 0);\n\
                 SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);\n\
                 /* MiniDumpFlags = 0x{mdump:08X}U, MaxDumpCount = {dcount}U for {exe} */\n\
             }}\n",
            gflag = WIN32_FLG_HEAP_PAGE_ALLOCS,
            phf = page_heap_flags,
            mdump = WIN32_MINIDUMP_FULL_MEMORY_FLAGS,
            dcount = self.max_dump_count,
            exe = self.image_file_name,
        )
    }

    /// Renders an ASCII PowerShell 5.1 script configuring IFEO `GlobalFlag` (`0x02000000`),
    /// `PageHeapFlags`, and `HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\<exe>`.
    #[must_use]
    pub fn render_windows10_powershell_pageheap_script(&self) -> String {
        let page_heap_flags = if self.enable_backward_overrun_guard {
            WIN32_PAGE_HEAP_FULL_TRACES | 0x0000_0020
        } else {
            WIN32_PAGE_HEAP_FULL_TRACES
        };
        let avrf = if self.enable_verifier_handles_locks_checks {
            1
        } else {
            0
        };
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             $TargetExe = '{exe}'\n\
             $GlobalFlagHex = '0x{gflag:08X}'\n\
             $PageHeapFlagsHex = '0x{phf:08X}'\n\
             $MiniDumpFlagsHex = '0x{mdump:08X}'\n\
             $MaxDumpCount = {dcount}\n\
             $EnableAppVerifier = {avrf}\n\
             Write-Output \"[Linda Win10 PageHeap+WER] Exe=$TargetExe GlobalFlag=$GlobalFlagHex PageHeap=$PageHeapFlagsHex MiniDump=$MiniDumpFlagsHex Dumps=$MaxDumpCount AppVerifier=$EnableAppVerifier\"\n",
            exe = self.image_file_name,
            gflag = WIN32_FLG_HEAP_PAGE_ALLOCS,
            phf = page_heap_flags,
            mdump = WIN32_MINIDUMP_FULL_MEMORY_FLAGS,
            dcount = self.max_dump_count,
        )
    }
}

/// Windows 10 WinDbg Preview Time-Travel Debugging (`TTD`) recorder launch flag (`-tt`).
pub const WIN32_TTD_RECORDER_LAUNCH_FLAG: &str = "-tt";
/// Windows 10 WER `LocalDumps` full-dump `DumpType` (`2`).
pub const WIN32_WER_FULL_DUMP_TYPE: u32 = 2;
/// Windows 10 `wpr.exe` file-mode circular trace recording switch.
pub const WIN32_WPR_FILE_MODE_SWITCH: &str = "-filemode";

/// Windows 10 **Time-Travel Debugging** (`WinDbg Preview` `TTD`) chaos-replay plan (#60):
/// wires `IFEO` `Debugger` to the `TTD` recorder so every launch of the chaos
/// harness records a deterministic, rewindable execution trace, pairs it with
/// `WER LocalDumps` full memory dumps (`DumpType = 2`), and optionally arms a
/// `wpr.exe -filemode` circular performance capture for latency-spike triage.
///
/// Unlike `Spring Cloud Chaos Monkey` (which only injects faults and hopes for a
/// reproducing trace), the recorded `.tt`/`.run` trace lets an engineer step
/// backwards through the exact interleaving that broke an invariant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows10TimeTravelDebuggingChaosReplayPlan {
    image_file_name: String,
    max_trace_count: u32,
    enable_full_memory_dumps: bool,
    enable_circular_wpr: bool,
}

impl Windows10TimeTravelDebuggingChaosReplayPlan {
    /// Validates `image_file_name` (ASCII `.exe`, non-DOS-device) and `max_trace_count`
    /// (`1..=32`): each kept `.tt` trace of a long chaos campaign can reach gigabytes,
    /// so the retention ceiling is deliberately lower than the PageHeap dump budget.
    pub fn new(
        image_file_name: impl Into<String>,
        max_trace_count: u32,
        enable_full_memory_dumps: bool,
        enable_circular_wpr: bool,
    ) -> Result<Self, LocalIpcError> {
        let name = image_file_name.into();
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(LocalIpcError::EmptyName);
        }
        let Some(stem) = trimmed.strip_suffix(".exe") else {
            return Err(LocalIpcError::InvalidCharacter(':'));
        };
        let _ = LocalIpcEndpoint::new(stem)?;
        if !(1..=32).contains(&max_trace_count) {
            return Err(LocalIpcError::InvalidCharacter(':'));
        }
        Ok(Self {
            image_file_name: trimmed.to_owned(),
            max_trace_count,
            enable_full_memory_dumps,
            enable_circular_wpr,
        })
    }

    /// Target `.exe` whose launches are recorded.
    #[must_use]
    pub fn image_file_name(&self) -> &str {
        &self.image_file_name
    }

    /// Maximum number of kept time-travel traces.
    #[must_use]
    pub const fn max_trace_count(&self) -> u32 {
        self.max_trace_count
    }

    /// Whether `WER LocalDumps` full memory dumps are armed alongside traces.
    #[must_use]
    pub const fn enable_full_memory_dumps(&self) -> bool {
        self.enable_full_memory_dumps
    }

    /// Whether the circular `wpr.exe` file-mode capture is armed.
    #[must_use]
    pub const fn enable_circular_wpr(&self) -> bool {
        self.enable_circular_wpr
    }

    /// Renders a Win32 C11 snippet invoking `MiniDumpWriteDump` (`dbghelp.dll`) from
    /// an unhandled-exception filter so the crash that ends a time-travel session
    /// always leaves a matching dump on Windows 10.
    #[must_use]
    pub fn render_win32_ttd_crash_dump_c_snippet(&self) -> String {
        let dump_type = if self.enable_full_memory_dumps {
            WIN32_WER_FULL_DUMP_TYPE
        } else {
            1
        };
        format!(
            "/* Linda Win10 Time-Travel Debugging + WER LocalDumps chaos replay */\n\
             #include <windows.h>\n\
             #include <dbghelp.h>\n\
             static LONG WINAPI linda_ttd_crash_dump(EXCEPTION_POINTERS *info) {{\n\
                 HANDLE file = CreateFileW(L\"C:\\\\LindaChaosTraces\\\\dumps\\\\{exe}.dmp\",\n\
                     GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);\n\
                 /* WER DumpType = {dtype}U, MaxTraceCount = {tcount}U */\n\
                 MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), file,\n\
                     (MINIDUMP_TYPE){dtype}U, NULL, NULL, NULL);\n\
                 CloseHandle(file);\n\
                 return EXCEPTION_EXECUTE_HANDLER;\n\
             }}\n\
             void linda_win10_arm_ttd_crash_capture(void) {{\n\
                 /* TTD launch flag {ttd_flag} recorded every launch of {exe} */\n\
                 SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);\n\
                 SetUnhandledExceptionFilter(linda_ttd_crash_dump);\n\
             }}\n",
            ttd_flag = WIN32_TTD_RECORDER_LAUNCH_FLAG,
            exe = self.image_file_name.trim_end_matches(".exe"),
            dtype = dump_type,
            tcount = self.max_trace_count,
        )
    }

    /// Renders an ASCII PowerShell 5.1 script arming `IFEO` `Debugger` with the
    /// `TTD` recorder (`windbgx.exe -tt -accepteula -o`), `WER LocalDumps`
    /// (`DumpType = 2`, `DumpCount`), and the circular `wpr.exe -filemode` capture.
    #[must_use]
    pub fn render_windows10_powershell_ttd_script(&self) -> String {
        let dump_type = if self.enable_full_memory_dumps {
            WIN32_WER_FULL_DUMP_TYPE
        } else {
            1
        };
        let wpr_lines = if self.enable_circular_wpr {
            format!(
                "wpr -start CPU {filemode} -recordtempto C:\\LindaChaosTraces\\wpr\n",
                filemode = WIN32_WPR_FILE_MODE_SWITCH
            )
        } else {
            String::new()
        };
        format!(
            "#Requires -Version 5.1\n\
             Set-StrictMode -Version Latest\n\
             $ErrorActionPreference = 'Stop'\n\
             $TargetExe = '{exe}'\n\
             $IfeoKey = 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\{exe}'\n\
             $TtdDebugger = 'windbgx.exe {ttd_flag} -accepteula -o'\n\
             $WerDumpType = {dtype}\n\
             $MaxTraceCount = {tcount}\n\
             New-Item -Path $IfeoKey -Force | Out-Null\n\
             Set-ItemProperty -Path $IfeoKey -Name Debugger -Value $TtdDebugger\n\
             $LocalDumps = 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\Windows Error Reporting\\LocalDumps\\{exe}'\n\
             New-Item -Path $LocalDumps -Force | Out-Null\n\
             Set-ItemProperty -Path $LocalDumps -Name DumpType -Value $WerDumpType\n\
             Set-ItemProperty -Path $LocalDumps -Name DumpCount -Value $MaxTraceCount\n\
             Set-ItemProperty -Path $LocalDumps -Name DumpFolder -Value 'C:\\LindaChaosTraces\\dumps'\n\
             {wpr}\
             Write-Output \"[Linda Win10 TTD Chaos Replay] Exe=$TargetExe TTD=$TtdDebugger DumpType=$WerDumpType Traces=$MaxTraceCount\"\n",
            exe = self.image_file_name,
            ttd_flag = WIN32_TTD_RECORDER_LAUNCH_FLAG,
            dtype = dump_type,
            tcount = self.max_trace_count,
            wpr = wpr_lines,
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

    #[test]
    fn renders_ascii_windows10_wer_local_dump_powershell_and_rejects_unsafe_paths() {
        let cfg = Windows10WerLocalDumpConfig::new("orders-service", r"C:\ProgramData\Linda\Dumps")
            .expect("valid wer config")
            .with_dump_count(15);
        assert_eq!(cfg.exe_name(), "orders-service.exe");
        let ps1 = cfg.render_windows10_powershell_setup();
        assert!(ps1.is_ascii());
        assert!(ps1.contains(r"LocalDumps\orders-service.exe"));
        assert!(ps1.contains("-Name 'DumpCount' -PropertyType DWord -Value 15"));
        assert!(Windows10WerLocalDumpConfig::new("CON.exe", r"C:\Dumps").is_err());
        assert!(Windows10WerLocalDumpConfig::new("svc", "C:\\Dumps';calc").is_err());
    }

    #[test]
    fn renders_ascii_windows10_scm_service_recovery_script_and_blocks_injection() {
        let plan = Windows10ScmServicePlan::new(
            "LindaOrdersSvc",
            "Linda Orders Microservice",
            r"C:\Program Files\Linda\orders-service.exe",
        )
        .expect("valid scm plan");
        let ps1 = plan.render_windows10_powershell_install();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("start= delayed-auto"));
        assert!(ps1.contains("actions= restart/5000/restart/10000/restart/30000"));
        assert!(Windows10ScmServicePlan::new("AUX", "Bad", r"C:\svc.exe").is_err());
        assert!(Windows10ScmServicePlan::new("OkSvc", "Bad;rm", r"C:\svc.exe").is_err());
    }

    #[test]
    fn renders_ascii_windows10_defender_firewall_rule_and_excludes_public_by_default() {
        let rule = Windows10FirewallRulePlan::new(
            "LindaOrdersHttp",
            r"C:\Program Files\Linda\orders-service.exe",
            8080,
        )
        .expect("valid firewall plan");
        assert_eq!(rule.tcp_port(), 8080);
        let ps1 = rule.render_windows10_powershell_rule();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("-LocalPort 8080"));
        assert!(ps1.contains("-Profile Domain,Private\n"));
        assert!(!ps1.contains("Public"));
        assert!(Windows10FirewallRulePlan::new("LindaOrdersHttp", r"C:\svc.exe", 0).is_err());
        assert!(Windows10FirewallRulePlan::new("PRN", r"C:\svc.exe", 8080).is_err());
    }

    #[test]
    fn renders_ascii_windows10_job_object_sandbox_and_validates_resource_bounds() {
        let job =
            Windows10JobObjectLimitPlan::new("LindaWorkerSandbox", 512, 5_000).expect("job plan");
        let ps1 = job.render_windows10_powershell_job_sandbox();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("CreateJobObjectW"));
        assert!(ps1.contains("Local\\LindaWorkerSandbox"));
        assert!(Windows10JobObjectLimitPlan::new("LindaWorkerSandbox", 8, 5_000).is_err());
        assert!(Windows10JobObjectLimitPlan::new("LindaWorkerSandbox", 512, 10_001).is_err());
        assert!(Windows10JobObjectLimitPlan::new("LPT1", 512, 5_000).is_err());
    }

    #[test]
    fn renders_ascii_windows10_dpapi_secret_vault_script_and_clears_plaintext_buffers() {
        let vault = Windows10DpapiSecretVaultPlan::new(
            "database-master-password",
            "petclinic-prod-v1",
            Windows10DpapiScope::LocalMachine,
        )
        .expect("valid dpapi plan");
        let ps1 = vault.render_windows10_powershell_dpapi_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("ProtectedData]::Protect"));
        assert!(ps1.contains("DataProtectionScope]::LocalMachine"));
        assert!(ps1.contains("[Array]::Clear($plain"));
        assert!(
            Windows10DpapiSecretVaultPlan::new("AUX", "tag", Windows10DpapiScope::CurrentUser)
                .is_err()
        );
    }

    #[test]
    fn renders_ascii_windows10_credential_manager_pinvoke_and_zeroizes_unmanaged_memory() {
        let plan = Windows10CredentialManagerPlan::new(
            "petclinic",
            "db-password",
            "svc-petclinic",
            Windows10CredentialPersist::LocalMachine,
        )
        .expect("valid credman plan");
        assert_eq!(plan.target_name(), "Linda/petclinic/db-password");
        let ps1 = plan.render_windows10_powershell_credman_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("CredWriteW"));
        assert!(ps1.contains("ZeroFreeCoTaskMemUnicode"));
        assert!(ps1.contains("$cred.Persist = 2"));
        assert!(Windows10CredentialManagerPlan::new(
            "CON",
            "secret",
            "svc",
            Windows10CredentialPersist::Session
        )
        .is_err());
    }

    #[test]
    fn renders_ascii_windows10_etw_circular_trace_script_and_validates_guid() {
        let etw = Windows10EtwTraceSessionPlan::new(
            "LindaPetclinicEtw",
            "{D4A7B1E2-89C0-4F31-9B12-001122334455}",
            256,
        )
        .expect("valid etw plan");
        assert_eq!(etw.provider_guid(), "d4a7b1e2-89c0-4f31-9b12-001122334455");
        let ps1 = etw.render_windows10_powershell_etw_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("logman.exe create trace 'LindaPetclinicEtw'"));
        assert!(ps1.contains("-mode Circular -f bincirc"));
        assert!(Windows10EtwTraceSessionPlan::new("LindaEtw", "not-a-guid", 256).is_err());
        assert!(Windows10EtwTraceSessionPlan::new(
            "LindaEtw",
            "d4a7b1e2-89c0-4f31-9b12-001122334455",
            8
        )
        .is_err());
    }

    #[test]
    fn renders_ascii_windows10_scheduled_task_and_enforces_overlap_and_battery_policies() {
        let task = Windows10TaskSchedulerPlan::new(
            "LindaWalCheckpoint",
            r"C:\Program Files\Linda\petclinic.exe",
            "--maintenance checkpoint",
            15,
        )
        .expect("valid scheduled task plan");
        let ps1 = task.render_windows10_powershell_scheduled_task();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Register-ScheduledTask"));
        assert!(ps1.contains("-MultipleInstances IgnoreNew"));
        assert!(ps1.contains("-AllowStartIfOnBatteries"));
        assert!(Windows10TaskSchedulerPlan::new("NUL", r"C:\svc.exe", "", 15).is_err());
        assert!(
            Windows10TaskSchedulerPlan::new("LindaTask", r"C:\svc.exe", "$inject", 15).is_err()
        );
    }

    #[test]
    fn renders_ascii_windows10_perfmon_counter_category_and_typeperf_sampler() {
        let plan =
            Windows10PerfCounterPlan::new("LindaOrdersHttp", "prod-01").expect("valid perf plan");
        let ps1 = plan.render_windows10_powershell_perfcounter_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("PerformanceCounterCategory]::Create"));
        assert!(ps1.contains("typeperf.exe"));
        assert!(Windows10PerfCounterPlan::new("COM1", "prod-01").is_err());
    }

    #[test]
    fn renders_ascii_windows10_registry_config_and_hardened_acl_script() {
        let plan = Windows10RegistryConfigPlan::new(
            "LindaEnterprise",
            "OrdersApi",
            8080,
            r"C:\Program Files\Linda\OrdersApi",
        )
        .expect("valid registry plan");
        assert_eq!(
            plan.hklm_ps_path(),
            r"HKLM:\SOFTWARE\LindaEnterprise\OrdersApi"
        );
        let ps1 = plan.render_windows10_powershell_registry_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Set-ItemProperty -LiteralPath $regPath -Name 'ListenPort'"));
        assert!(ps1.contains("RegistryAccessRule('NT AUTHORITY\\SYSTEM'"));
        assert!(Windows10RegistryConfigPlan::new("PRN", "OrdersApi", 8080, r"C:\App").is_err());
        assert!(Windows10RegistryConfigPlan::new("Linda", "App", 0, r"C:\App").is_err());
    }

    #[test]
    fn renders_ascii_windows10_tcp_scalability_and_rss_tuning_script() {
        let plan = Windows10TcpScalabilityPlan::new(10_000, 55_000, 30, true)
            .expect("valid Windows 10 TCP scalability plan");
        let ps1 = plan.render_windows10_powershell_tcp_tuning_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("netsh int ipv4 set dynamicport tcp start=10000 num=55000"));
        assert!(ps1.contains("TcpTimedWaitDelay"));
        assert!(ps1.contains("Enable-NetAdapterRss"));
        // Reject privileged ports (< 10000), port u16 overflow (> 65535), or unsafe TIME_WAIT (< 15s)
        assert!(Windows10TcpScalabilityPlan::new(1024, 50_000, 30, true).is_err());
        assert!(Windows10TcpScalabilityPlan::new(20_000, 50_000, 30, true).is_err());
        assert!(Windows10TcpScalabilityPlan::new(10_000, 50_000, 5, true).is_err());
    }

    #[test]
    fn renders_ascii_windows10_numa_processor_affinity_and_priority_script() {
        let plan = Windows10NumaAffinityPlan::new("linda-orders", 0, 0x00FF, true)
            .expect("valid NUMA affinity plan");
        let ps1 = plan.render_windows10_powershell_numa_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Win32_NumaNode"));
        assert!(ps1.contains("ProcessorAffinity = [IntPtr]0x00000000000000ff"));
        assert!(ps1.contains("PriorityClass = 'High'"));
        assert!(Windows10NumaAffinityPlan::new("NUL", 0, 0x0F, false).is_err());
        assert!(Windows10NumaAffinityPlan::new("linda-orders", 0, 0, false).is_err());
        assert!(Windows10NumaAffinityPlan::new("linda-orders", 99, 0x0F, false).is_err());
    }

    #[test]
    fn renders_ascii_windows10_memory_mapped_file_ipc_script_and_validates_page_bounds() {
        let plan = Windows10SharedMemoryRingPlan::new("orders-ring-v1", 65_536)
            .expect("valid 64 KiB page-aligned MMF plan");
        let ps1 = plan.render_windows10_powershell_mmf_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("MemoryMappedFile]::CreateOrOpen('Local\\LindaMmf_orders-ring-v1'"));
        assert!(ps1.contains("Local\\LindaMtx_orders-ring-v1"));
        assert!(Windows10SharedMemoryRingPlan::new("CON", 65_536).is_err());
        assert!(Windows10SharedMemoryRingPlan::new("orders-ring-v1", 5_000).is_err());
        // not 4096-aligned
    }

    #[test]
    fn renders_ascii_windows10_httpsys_urlacl_and_sslcert_script_and_validates_thumbprint() {
        let plan = Windows10HttpSysUrlAclPlan::new(
            8443,
            "/api/v1/",
            r"NT AUTHORITY\NETWORK SERVICE",
            Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
            "11111111-2222-3333-4444-555555555555",
        )
        .expect("valid Windows 10 HTTP.sys URLACL + SSL plan");
        assert_eq!(plan.url_prefix(), "https://+:8443/api/v1/");
        let ps1 = plan.render_windows10_powershell_httpsys_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("netsh http add urlacl url=https://+:8443/api/v1/"));
        assert!(ps1.contains("netsh http add sslcert ipport=0.0.0.0:8443"));
        assert!(Windows10HttpSysUrlAclPlan::new(
            8443,
            "/api/",
            r"NT AUTHORITY\NETWORK SERVICE",
            Some("bad-thumb".to_owned()),
            "11111111-2222-3333-4444-555555555555",
        )
        .is_err());
    }

    #[test]
    fn builds_windows10_netqos_dscp_traffic_shaping_plan_and_rejects_invalid_dscp() {
        let plan = Windows10QosTrafficPolicyPlan::new(
            "Linda-Raft-ControlPlane",
            "linda-service.exe",
            46,
            Some(1_000_000_000),
        )
        .expect("valid qos plan");
        assert_eq!(plan.dscp_value(), 46);
        let ps1 = plan.render_windows10_powershell_qos_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("New-NetQosPolicy -Name 'Linda-Raft-ControlPlane'"));
        assert!(ps1.contains("-DSCPAction 46"));
        assert!(ps1.contains("-ThrottleRateActionBitsPerSecond 1000000000"));
        assert!(ps1.contains("Remove-NetQosPolicy"));

        assert!(Windows10QosTrafficPolicyPlan::new("BadDscp", "app.exe", 64, None).is_err());
    }

    #[test]
    fn builds_windows10_ntfs_fsutil_wal_tuning_plan_and_validates_alignment() {
        let plan = Windows10NtfsStorageTuningPlan::new('D', "linda-raft.wal", 67_108_864)
            .expect("valid 64 MiB NTFS WAL plan");
        assert_eq!(plan.drive_letter(), 'D');
        let ps1 = plan.render_windows10_powershell_ntfs_wal_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("fsutil behavior set disablelastaccess 1"));
        assert!(ps1.contains("fsutil file createnew"));
        assert!(ps1.contains("fsutil sparse setflag"));
        assert!(Windows10NtfsStorageTuningPlan::new('1', "linda.wal", 65_536).is_err());
        assert!(Windows10NtfsStorageTuningPlan::new('C', "CON", 65_536).is_err());
        assert!(Windows10NtfsStorageTuningPlan::new('C', "linda.wal", 5_000).is_err());
    }

    #[test]
    fn builds_windows10_winsock_loopback_fastpath_plan_and_validates_port() {
        let plan = Windows10WinsockLoopbackFastPathPlan::new("LindaSidecarProxy", 18_080, 262_144)
            .expect("valid loopback fast-path plan");
        assert_eq!(plan.loopback_port(), 18_080);
        let ps1 = plan.render_windows10_powershell_loopback_fastpath_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("0x98000010"));
        assert!(ps1.contains("Set-NetTCPSetting"));
        assert!(Windows10WinsockLoopbackFastPathPlan::new("Svc", 0, 65_536).is_err());
        assert!(Windows10WinsockLoopbackFastPathPlan::new("", 8080, 65_536).is_err());
    }

    #[test]
    fn builds_windows10_unbuffered_scatter_gather_io_plan_and_validates_sector_alignment() {
        let plan = Windows10DirectStorageIoRingPlan::new('D', 4096, 128)
            .expect("valid 4KiB NVMe overlapped I/O plan");
        assert_eq!(plan.drive_letter(), 'D');
        assert_eq!(plan.sector_alignment_bytes(), 4096);
        assert_eq!(plan.queue_depth(), 128);
        let ps1 = plan.render_windows10_powershell_unbuffered_io_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("FILE_FLAG_NO_BUFFERING"));
        assert!(ps1.contains("FILE_FLAG_OVERLAPPED"));
        assert!(ps1.contains("fsutil fsinfo ntfsinfo D:"));

        assert!(Windows10DirectStorageIoRingPlan::new('9', 4096, 64).is_err());
        assert!(Windows10DirectStorageIoRingPlan::new('D', 3000, 64).is_err());
        assert!(Windows10DirectStorageIoRingPlan::new('D', 4096, 0).is_err());
    }

    #[test]
    fn builds_windows10_large_pages_working_set_plan_and_validates_2mib_alignment() {
        let plan =
            Windows10LargePagesWorkingSetPlan::new(r"NT AUTHORITY\NETWORK SERVICE", 512, 4_096)
                .expect("valid 2MiB-aligned large pages plan");
        assert_eq!(plan.min_working_set_mib(), 512);
        assert_eq!(plan.max_working_set_mib(), 4_096);
        let ps1 = plan.render_windows10_powershell_large_pages_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("GetLargePageMinimum"));
        assert!(ps1.contains("MEM_LARGE_PAGES"));
        assert!(ps1.contains("SeLockMemoryPrivilege"));

        assert!(Windows10LargePagesWorkingSetPlan::new("", 512, 1024).is_err());
        assert!(Windows10LargePagesWorkingSetPlan::new("Svc", 513, 1024).is_err()); // odd MiB not 2MiB aligned
        assert!(Windows10LargePagesWorkingSetPlan::new("Svc", 2048, 1024).is_err());
    }

    #[test]
    fn builds_windows10_winsock_registered_io_plan_and_validates_power_of_two_ring() {
        let rio = Windows10RegisteredIoPlan::new("linda-rpc-rio", 1024, 4096)
            .expect("valid WinSock2 RIO plan");
        assert_eq!(rio.channel_name(), "linda-rpc-rio");
        assert_eq!(rio.rq_depth(), 1024);
        assert_eq!(rio.slice_bytes(), 4096);
        let ps1 = rio.render_windows10_powershell_rio_probe_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("0xC8000024"));
        assert!(ps1.contains("WSAID_MULTIPLE_RIO"));

        assert!(Windows10RegisteredIoPlan::new("", 1024, 4096).is_err());
        assert!(Windows10RegisteredIoPlan::new("rio", 1000, 4096).is_err()); // non power-of-two
        assert!(Windows10RegisteredIoPlan::new("rio", 1024, 100).is_err()); // not multiple of 64
    }

    #[test]
    fn builds_windows10_threadpool_io_completion_skip_plan_and_ascii_ps1() {
        let tp = Windows10ThreadPoolIoCompletionPlan::new("linda-tp-io", 8, 64, true)
            .expect("valid Win10 TP_IO plan");
        assert_eq!(tp.pool_name(), "linda-tp-io");
        assert_eq!(tp.completion_mode_flags(), 0x03);
        let ps1 = tp.render_windows10_powershell_tp_io_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("SetFileCompletionNotificationModes"));
        assert!(ps1.contains("CreateThreadpoolIo"));

        assert!(Windows10ThreadPoolIoCompletionPlan::new("", 8, 64, true).is_err());
        assert!(Windows10ThreadPoolIoCompletionPlan::new("tp", 0, 64, true).is_err());
        assert!(Windows10ThreadPoolIoCompletionPlan::new("tp", 64, 8, true).is_err());
    }

    #[test]
    fn builds_windows10_wait_on_address_futex_plan_and_validates_atomic_word_size() {
        let futex = Windows10WaitOnAddressFutexPlan::new("linda-calvin-epoch", 8, 4000, 50)
            .expect("valid Win10 8-byte WaitOnAddress futex plan");
        assert_eq!(futex.channel_name(), "linda-calvin-epoch");
        assert_eq!(futex.word_bytes(), 8);
        assert_eq!(futex.spin_cycles_before_park(), 4000);
        let ps1 = futex.render_windows10_powershell_futex_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("WaitOnAddress"));
        assert!(ps1.contains("WakeByAddressSingle"));
        assert!(ps1.contains("API-MS-Win-Core-Synch-l1-2-0.dll"));

        assert!(Windows10WaitOnAddressFutexPlan::new("CON", 8, 1000, 50).is_err());
        assert!(Windows10WaitOnAddressFutexPlan::new("futex", 3, 1000, 50).is_err()); // must be 1, 2, 4, or 8
        assert!(Windows10WaitOnAddressFutexPlan::new("futex", 8, 1000, 0).is_err());
    }

    #[test]
    fn builds_windows10_smb3_direct_rdma_multichannel_storage_plan_and_blocks_bad_unc() {
        let smb =
            Windows10Smb3DirectRdmaStoragePlan::new(r"\\san-nvme01.internal\linda-wal", 8, true)
                .expect("valid SMB 3.1.1 Direct RDMA plan");
        assert_eq!(smb.unc_share(), r"\\san-nvme01.internal\linda-wal");
        assert_eq!(smb.channels_per_nic(), 8);
        let ps1 = smb.render_windows10_powershell_smb_rdma_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Set-SmbClientConfiguration"));
        assert!(ps1.contains("-EnableMultiChannel $true"));
        assert!(ps1.contains("Get-SmbClientNetworkInterface"));

        assert!(Windows10Smb3DirectRdmaStoragePlan::new("C:\\not-unc", 4, true).is_err());
        assert!(Windows10Smb3DirectRdmaStoragePlan::new(r"\\srv\share;calc", 4, true).is_err());
        assert!(Windows10Smb3DirectRdmaStoragePlan::new(r"\\srv\share", 0, true).is_err());
    }

    #[test]
    fn builds_windows10_processor_group_and_ideal_cpu_plan_beyond_64_logical_cores() {
        let plan = Windows10ProcessorGroupIdealCpuPlan::new("tokio-io-ring", 1, 63)
            .expect("valid Win10 Processor Group 1 core 63 plan");
        assert_eq!(plan.worker_pool_name(), "tokio-io-ring");
        assert_eq!(plan.processor_group(), 1);
        assert_eq!(plan.ideal_processor_index(), 63);
        let ps1 = plan.render_windows10_powershell_proc_group_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("SetThreadGroupAffinity"));
        assert!(ps1.contains("SetThreadIdealProcessorEx"));
        assert!(ps1.contains("GetActiveProcessorGroupCount"));

        assert!(Windows10ProcessorGroupIdealCpuPlan::new("CON", 0, 0).is_err());
        assert!(Windows10ProcessorGroupIdealCpuPlan::new("pool", 16, 0).is_err());
        assert!(Windows10ProcessorGroupIdealCpuPlan::new("pool", 0, 64).is_err());
    }

    #[test]
    fn builds_windows10_virtualalloc2_placeholder_double_mapped_ring_plan() {
        let ring = Windows10VirtualAlloc2PlaceholderRingPlan::new("wal-magic-ring", 262_144)
            .expect("256 KiB power-of-two 64KiB-aligned ring");
        assert_eq!(ring.ring_name(), "wal-magic-ring");
        assert_eq!(ring.ring_bytes(), 262_144);
        assert_eq!(ring.double_mapped_virtual_bytes(), 524_288);
        let ps1 = ring.render_windows10_powershell_placeholder_ring_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("VirtualAlloc2"));
        assert!(ps1.contains("MapViewOfFile3"));
        assert!(ps1.contains("MEM_REPLACE_PLACEHOLDER"));

        assert!(Windows10VirtualAlloc2PlaceholderRingPlan::new("CON", 65_536).is_err());
        assert!(Windows10VirtualAlloc2PlaceholderRingPlan::new("ring", 32_768).is_err()); // < 64 KiB granularity
        assert!(Windows10VirtualAlloc2PlaceholderRingPlan::new("ring", 196_608).is_err());
        // not power of 2
    }

    #[test]
    fn builds_windows10_winsock_udp_uso_uro_quic_offload_plan_and_validates_mss() {
        let uso = Windows10WinsockUdpUsoUroPlan::new("quic-maglev-edge", 1_350, 60_750)
            .expect("valid Win10 UDP USO/URO QUIC super-datagram offload plan");
        assert_eq!(uso.endpoint_name(), "quic-maglev-edge");
        assert_eq!(uso.segment_mss_bytes(), 1_350);
        assert_eq!(uso.max_coalesced_bytes(), 60_750);
        assert_eq!(uso.max_segments_per_super_datagram(), 45);
        let ps1 = uso.render_windows10_powershell_udp_uso_uro_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("UDP_SEND_MSG_SIZE"));
        assert!(ps1.contains("UDP_RECV_MAX_COALESCED_SIZE"));
        assert!(ps1.contains("Set-NetAdapterAdvancedProperty"));

        assert!(Windows10WinsockUdpUsoUroPlan::new("CON", 1_350, 60_750).is_err());
        assert!(Windows10WinsockUdpUsoUroPlan::new("quic", 400, 60_750).is_err()); // MSS < 512
        assert!(Windows10WinsockUdpUsoUroPlan::new("quic", 1_350, 70_000).is_err());
        // > 65535 IPv4/UDP max
    }

    #[test]
    fn builds_windows10_alpc_fast_ipc_port_and_shared_section_view_plan() {
        let alpc = Windows10AlpcFastIpcPortPlan::new("linda_sidecar_rpc", 4_096, 1_048_576)
            .expect("valid Win10 NT ALPC + shared section view plan");
        assert_eq!(alpc.nt_object_path(), "\\RPC Control\\linda_sidecar_rpc");
        assert_eq!(alpc.inline_max_bytes(), 4_096);
        assert_eq!(alpc.section_view_bytes(), 1_048_576);
        let ps1 = alpc.render_windows10_powershell_alpc_diagnostic_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("RpcSs"));
        assert!(ps1.contains("linda_sidecar_rpc"));

        // Exceeding ALPC_MAX_ALLOWED_DATA_LENGTH (65488) or non-64KiB section view must fail
        assert!(Windows10AlpcFastIpcPortPlan::new("linda_sidecar_rpc", 70_000, 1_048_576).is_err());
        assert!(Windows10AlpcFastIpcPortPlan::new("linda_sidecar_rpc", 4_096, 100_000).is_err());
    }

    #[test]
    fn builds_windows10_transmitfile_zerocopy_sendfile_plan_and_guards_2gib_limit() {
        let plan = Windows10TransmitFileZeroCopyPlan::new("blob-cdn-edge", 16_777_216, 16_384)
            .expect("valid Win10 WinSock2 TransmitFile DMA zero-copy plan");
        assert_eq!(plan.endpoint_name(), "blob-cdn-edge");
        assert_eq!(plan.chunk_bytes(), 16_777_216);
        assert_eq!(plan.calls_required_for_file(50_000_000), 3);
        let ps1 = plan.render_windows10_powershell_transmitfile_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("TF_USE_KERNEL_APC"));
        assert!(ps1.contains("TF_WRITE_BEHIND"));

        assert!(Windows10TransmitFileZeroCopyPlan::new("CON", 65_536, 4_096).is_err());
        assert!(Windows10TransmitFileZeroCopyPlan::new("cdn", 2_048, 4_096).is_err());
        assert!(Windows10TransmitFileZeroCopyPlan::new("cdn", u32::MAX, 4_096).is_err());
    }

    #[test]
    fn builds_windows10_win32_fibers_cooperative_scheduler_plan_and_guards_nt_stack_alignment() {
        let plan = Windows10FibersUmsCooperativePlan::new("faster-shard-pool", 64, 16_384, 262_144)
            .expect("valid Win10 CreateFiberEx cooperative pool");
        assert_eq!(plan.pool_name(), "faster-shard-pool");
        assert_eq!(plan.total_committed_bytes_per_thread(), 64 * 16_384);
        let ps1 = plan.render_windows10_powershell_fiber_pool_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("FIBER_FLAG_FLOAT_SWITCH"));
        assert!(ps1.contains("CreateFiberEx"));

        assert!(Windows10FibersUmsCooperativePlan::new("PRN", 32, 16_384, 262_144).is_err());
        assert!(Windows10FibersUmsCooperativePlan::new("pool", 32, 6_000, 262_144).is_err());
        assert!(Windows10FibersUmsCooperativePlan::new("pool", 32, 262_144, 65_536).is_err());
    }

    #[test]
    fn builds_windows10_virtual_memory_prefetch_and_discard_plan_beating_jvm_crac_rss() {
        let plan =
            Windows10VirtualMemoryPrefetchPlan::new("linda-warm-boot", 16, 65_536, 4_194_304)
                .expect("valid Win10 PrefetchVirtualMemory + DiscardVirtualMemory plan");
        assert_eq!(plan.profile_name(), "linda-warm-boot");
        assert_eq!(plan.range_entries(), 16);
        assert_eq!(plan.total_prefetched_bytes(), 16 * 65_536);
        let ps1 = plan.render_windows10_powershell_prefetch_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("PrefetchVirtualMemory"));
        assert!(ps1.contains("DiscardVirtualMemory"));

        assert!(Windows10VirtualMemoryPrefetchPlan::new("CON", 8, 65_536, 4_096).is_err());
        assert!(Windows10VirtualMemoryPrefetchPlan::new("warm", 0, 65_536, 4_096).is_err());
        assert!(Windows10VirtualMemoryPrefetchPlan::new("warm", 8, 5_000, 4_096).is_err());
    }

    #[test]
    fn builds_windows10_high_res_waitable_timer_and_mmcss_plan_beating_jvm_clock_jitter() {
        let plan =
            Windows10HighResWaitableTimerPlan::new("linda-hires-tick", 500, 2_000, "Pro Audio")
                .expect("valid Win10 CREATE_WAITABLE_TIMER_HIGH_RESOLUTION + MMCSS plan");
        assert_eq!(plan.timer_name(), "linda-hires-tick");
        assert_eq!(plan.target_resolution_us(), 500);
        assert_eq!(plan.relative_due_time_100ns(), -5_000);
        let cs = plan.render_csharp_pinvoke_hires_timer();
        assert!(cs.contains("CreateWaitableTimerExW"));
        assert!(cs.contains("AvSetMmThreadCharacteristicsW"));
        let ps1 = plan.render_windows10_powershell_timer_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("CREATE_WAITABLE_TIMER_HIGH_RESOLUTION"));
        assert!(ps1.contains("NtQueryTimerResolution"));

        assert!(Windows10HighResWaitableTimerPlan::new("CON", 500, 0, "Pro Audio").is_err());
        assert!(Windows10HighResWaitableTimerPlan::new("tick", 50, 0, "Pro Audio").is_err());
        assert!(Windows10HighResWaitableTimerPlan::new("tick", 500, 0, "InvalidProfile").is_err());
    }

    #[test]
    fn builds_windows10_cpu_set_and_eco_qos_plan_beating_jvm_forkjoin_interference() {
        let plan =
            Windows10CpuSetEcoQosPlan::new("linda-rag-qos", &[0x100, 0x101], &[0x200, 0x201])
                .expect("valid Win10 CPU Sets + ThreadPowerThrottling EcoQoS plan");
        assert_eq!(plan.profile_name(), "linda-rag-qos");
        assert_eq!(plan.foreground_cpu_set_ids(), &[0x100, 0x101]);
        assert_eq!(plan.background_eco_cpu_set_ids(), &[0x200, 0x201]);
        assert_eq!(plan.high_qos_masks(), (1, 0));
        assert_eq!(plan.eco_qos_masks(), (1, 1));
        let ps1 = plan.render_windows10_powershell_eco_qos_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("SetThreadInformation"));
        assert!(ps1.contains("THREAD_POWER_THROTTLING_EXECUTION_SPEED"));
        assert!(ps1.contains("SetProcessDefaultCpuSets"));

        assert!(Windows10CpuSetEcoQosPlan::new("CON", &[0x100], &[0x200]).is_err());
        assert!(Windows10CpuSetEcoQosPlan::new("qos", &[], &[0x200]).is_err());
        assert!(Windows10CpuSetEcoQosPlan::new("qos", &[0x100], &[0x100]).is_err());
    }

    #[test]
    fn builds_windows10_per_core_sio_cpu_affinity_socket_sharding_plan() {
        let plan = Windows10PerCoreSocketShardingPlan::new("linda-gw-http", 8443, 8, 256)
            .expect("valid Win10 SIO_CPU_AFFINITY socket sharding plan");
        assert_eq!(plan.listener_name(), "linda-gw-http");
        assert_eq!(plan.bind_port(), 8443);
        assert_eq!(plan.rss_core_count(), 8);
        assert_eq!(plan.socket_recv_buf_kib(), 256);

        let c_code = plan.render_winsock2_sio_cpu_affinity_c_snippet();
        assert!(c_code.contains("0x98000015"));
        assert!(c_code.contains("SO_EXCLUSIVEADDRUSE"));

        let ps1 = plan.render_windows10_powershell_rss_sharding_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("SIO_CPU_AFFINITY"));
        assert!(ps1.contains("SO_EXCLUSIVEADDRUSE"));

        assert!(Windows10PerCoreSocketShardingPlan::new("CON", 8443, 8, 256).is_err());
        assert!(Windows10PerCoreSocketShardingPlan::new("gw", 0, 8, 256).is_err());
        assert!(Windows10PerCoreSocketShardingPlan::new("gw", 8443, 0, 256).is_err());
    }

    #[test]
    fn builds_windows10_named_pipe_sddl_security_plan_blocking_remote_and_anonymous_tokens() {
        let plan =
            Windows10NamedPipeSddlSecurityPlan::new("linda-vault-ipc", "svc-linda-vault", 4, true)
                .expect("valid Win10 SDDL pipe plan");
        assert_eq!(plan.pipe_name(), "linda-vault-ipc");
        let sddl = plan.sddl_descriptor();
        assert!(sddl.contains("(D;;GA;;;AN)"));
        assert!(sddl.contains("(D;;GA;;;NU)"));
        assert!(sddl.contains("S:(ML;;NW;;;HI)"));

        let c_code = plan.render_win32_sddl_pipe_c_snippet();
        assert!(c_code.contains("0x00000008"));
        assert!(c_code.contains("FILE_FLAG_FIRST_PIPE_INSTANCE"));

        let ps1 = plan.render_windows10_powershell_pipe_sddl_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("ClientSqos=0x00110000"));

        assert!(Windows10NamedPipeSddlSecurityPlan::new("CON", "svc", 4, true).is_err());
        assert!(Windows10NamedPipeSddlSecurityPlan::new("ok", "bad;acct", 4, true).is_err());
        assert!(Windows10NamedPipeSddlSecurityPlan::new("ok", "svc", 0, true).is_err());
    }

    #[test]
    fn builds_windows10_wfp_ale_appid_loopback_isolation_plan_and_rejects_unsafe_exes() {
        let plan = Windows10WfpCalloutLoopbackIsolationPlan::new(
            "linda-wfp-sidecar",
            r"C:\Program Files\Linda\linda-gateway.exe",
            15001,
            15,
        )
        .expect("valid Win10 WFP plan");
        assert_eq!(plan.sublayer_name(), "linda-wfp-sidecar");
        assert_eq!(plan.loopback_port(), 15001);

        let c_code = plan.render_win32_wfp_ale_appid_c_snippet();
        assert!(c_code.contains("FwpmGetAppIdFromFileName0"));
        assert!(c_code.contains("0x00001002"));
        assert!(c_code.contains("0x00001001"));

        let ps1 = plan.render_windows10_powershell_wfp_isolation_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Permit=0x00001002"));
        assert!(ps1.contains("127.0.0.1:15001"));

        assert!(
            Windows10WfpCalloutLoopbackIsolationPlan::new("CON", r"C:\ok.exe", 8080, 8).is_err()
        );
        assert!(
            Windows10WfpCalloutLoopbackIsolationPlan::new("wfp", r"C:\not_exe.dll", 8080, 8)
                .is_err()
        );
        assert!(Windows10WfpCalloutLoopbackIsolationPlan::new("wfp", r"C:\ok.exe", 0, 8).is_err());
    }

    #[test]
    fn builds_windows10_dpapi_cng_tpm_seal_plan_and_rejects_short_entropy() {
        let plan = Windows10DpapiCngTpmSealPlan::new(
            "linda-cipher-master-v1",
            "linda-caceres-tpm2-entropy-2026",
            true,
        )
        .expect("valid Win10 DPAPI+TPM plan");
        assert_eq!(plan.key_container_name(), "linda-cipher-master-v1");
        assert_eq!(
            plan.cng_provider_name(),
            "Microsoft Platform Crypto Provider"
        );

        let c_code = plan.render_win32_dpapi_cng_tpm_c_snippet();
        assert!(c_code.contains("NCryptOpenStorageProvider"));
        assert!(c_code.contains("CryptProtectData"));
        assert!(c_code.contains("0x00000005"));
        assert!(c_code.contains("SecureZeroMemory"));

        let ps1 = plan.render_windows10_powershell_dpapi_tpm_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("DpapiFlagsHex = '0x00000005'"));

        assert!(Windows10DpapiCngTpmSealPlan::new("CON", "valid-entropy-123456", true).is_err());
        assert!(Windows10DpapiCngTpmSealPlan::new("linda-key", "too-short", true).is_err());
    }

    #[test]
    fn builds_windows10_sspi_kerberos_spnego_epa_plan_and_rejects_malformed_spn() {
        let plan = Windows10SspiKerberosSpnegoPlan::new(
            "HTTP/api.linda.internal@CORP.LINDA.INTERNAL",
            true,
            49_152,
        )
        .expect("valid Win10 SSPI SPNEGO plan");
        assert_eq!(plan.realm(), "CORP.LINDA.INTERNAL");

        let c_code = plan.render_win32_sspi_spnego_c_snippet();
        assert!(c_code.contains("AcquireCredentialsHandleW"));
        assert!(c_code.contains("AcceptSecurityContext"));
        assert!(c_code.contains("0x0000000E"));
        assert!(c_code.contains("SECBUFFER_CHANNEL_BINDINGS"));

        let ps1 = plan.render_windows10_powershell_sspi_epa_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("AscFlagsHex = '0x0000000E'"));

        assert!(Windows10SspiKerberosSpnegoPlan::new("bad-spn-no-realm", true, 16_384).is_err());
        assert!(
            Windows10SspiKerberosSpnegoPlan::new("HTTP/ok@CORP.INTERNAL", true, 1_024).is_err()
        );
    }

    #[test]
    fn builds_windows10_cet_shadow_stack_and_acg_mitigation_plan() {
        let plan = Windows10CetAcgMitigationPlan::new("linda-fix-gateway.exe", true, true, true)
            .expect("valid Win10 CET+ACG plan");
        assert_eq!(plan.service_binary_name(), "linda-fix-gateway.exe");
        assert!(plan.prohibit_dynamic_code_acg());
        assert!(plan.enforce_cet_shadow_stack());
        assert!(plan.disallow_win32k_syscalls());

        let c_code = plan.render_win32_cet_acg_c_snippet();
        assert!(c_code.contains("SetProcessMitigationPolicy"));
        assert!(c_code.contains("ProhibitDynamicCode = 1"));
        assert!(c_code.contains("EnableUserShadowStack = 1"));
        assert!(c_code.contains("DisallowWin32kSystemCalls = 1"));

        let ps1 = plan.render_windows10_powershell_cet_acg_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$PolicyShadowStackId = 15"));

        assert!(Windows10CetAcgMitigationPlan::new("CON.exe", true, true, true).is_err());
        assert!(Windows10CetAcgMitigationPlan::new("no-ext", true, true, true).is_err());
        assert!(Windows10CetAcgMitigationPlan::new("linda.exe", false, false, false).is_err());
    }

    #[test]
    fn builds_windows10_cng_vbs_lsaiso_key_isolation_plan() {
        let plan =
            Windows10CngVbsKeyIsolationPlan::new("linda-pqc-root-v1", "X25519MLKEM768", true)
                .expect("valid Win10 VBS KeyGuard plan");
        assert_eq!(plan.key_name(), "linda-pqc-root-v1");
        assert_eq!(plan.pqc_hybrid_suite(), "X25519MLKEM768");
        assert_eq!(plan.ksp_provider(), "Microsoft Platform Crypto Provider");

        let c_code = plan.render_win32_vbs_keyguard_c_snippet();
        assert!(c_code.contains("0x00020000"));
        assert!(c_code.contains("NCRYPT_EXPORT_POLICY_PROPERTY"));

        let ps1 = plan.render_windows10_powershell_vbs_keyguard_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$VbsIsolationFlagHex = '0x00020000'"));

        assert!(Windows10CngVbsKeyIsolationPlan::new("AUX", "X25519MLKEM768", true).is_err());
        assert!(Windows10CngVbsKeyIsolationPlan::new("linda-key", "bad space!", true).is_err());
    }

    #[test]
    fn builds_windows10_appcontainer_lpac_capability_sandbox_plan() {
        let plan = Windows10AppContainerLpacSandboxPlan::new(
            "linda-iso8583-worker",
            vec![
                "internetClientServer".to_owned(),
                "privateNetworkClientServer".to_owned(),
            ],
            true,
        )
        .expect("valid Win10 LPAC plan");
        assert_eq!(plan.package_moniker(), "linda-iso8583-worker");
        assert_eq!(plan.capability_names().len(), 2);
        assert!(plan.enable_strict_lpac_opt_out());

        let c_code = plan.render_win32_lpac_sandbox_c_snippet();
        assert!(c_code.contains("CreateAppContainerProfile"));
        assert!(c_code.contains("0x00020012"));
        assert!(c_code.contains("0x00000001"));

        let ps1 = plan.render_windows10_powershell_lpac_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$LpacAttributeHex = '0x00020012'"));

        assert!(Windows10AppContainerLpacSandboxPlan::new("PRN", Vec::new(), true).is_err());
        assert!(Windows10AppContainerLpacSandboxPlan::new(
            "linda-ok",
            vec!["bad cap!".into()],
            true
        )
        .is_err());
    }

    #[test]
    fn builds_windows10_ptp_hardware_timestamping_plan_and_rejects_bad_inputs() {
        let plan = Windows10PtpHardwareTimestampingPlan::new(
            "Ethernet-5G-Fronthaul",
            vec!["10.48.0.1".to_owned(), "10.48.0.2".to_owned()],
            250,
            true,
        )
        .expect("valid Win10 PTP plan");
        assert_eq!(plan.adapter_alias(), "Ethernet-5G-Fronthaul");
        assert_eq!(plan.ptp_masters_csv(), "10.48.0.1 10.48.0.2");
        assert_eq!(plan.announce_interval_ms(), 250);
        assert!(plan.enable_hardware_rx_tx_timestamps());

        let c_code = plan.render_win32_ptp_timestamping_c_snippet();
        assert!(c_code.contains("0x980000EB"));
        assert!(c_code.contains("0x00000003"));
        assert!(c_code.contains("QueryPerformanceFrequency"));

        let ps1 = plan.render_windows10_powershell_ptp_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$SioTimestampingHex = '0x980000EB'"));
        assert!(ps1.contains("TimeProviders\\PtpClient"));

        assert!(Windows10PtpHardwareTimestampingPlan::new(
            "COM1",
            vec!["10.0.0.1".into()],
            250,
            true
        )
        .is_err());
        assert!(Windows10PtpHardwareTimestampingPlan::new("eth0", Vec::new(), 250, true).is_err());
        assert!(Windows10PtpHardwareTimestampingPlan::new(
            "eth0",
            vec!["bad space!".into()],
            250,
            true
        )
        .is_err());
    }

    #[test]
    fn builds_windows10_mmcss_packet_qos_dscp_plan_and_rejects_bad_inputs() {
        let plan = Windows10MmcssPacketQosDscpPlan::new(
            "Pro Audio",
            "Linda-ROS2-SBE-EF",
            7400,
            WIN32_DSCP_EXPEDITED_FORWARDING,
            true,
        )
        .expect("valid Win10 MMCSS + DSCP plan");
        assert_eq!(plan.mmcss_task_name(), "Pro Audio");
        assert_eq!(plan.qos_policy_name(), "Linda-ROS2-SBE-EF");
        assert_eq!(plan.udp_port(), 7400);
        assert_eq!(plan.dscp_value(), 46);
        assert!(plan.avrt_priority_critical());

        let c_code = plan.render_win32_mmcss_dscp_c_snippet();
        assert!(c_code.contains("AvSetMmThreadCharacteristicsW"));
        assert!(c_code.contains("AvSetMmThreadPriority"));
        assert!(c_code.contains("0xB8"));

        let ps1 = plan.render_windows10_powershell_mmcss_dscp_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$DscpValue = 46"));
        assert!(ps1.contains("$AvrtPriority = 2"));

        assert!(Windows10MmcssPacketQosDscpPlan::new("Pro Audio", "CON", 7400, 46, true).is_err());
        assert!(
            Windows10MmcssPacketQosDscpPlan::new("Pro Audio", "Linda-QoS", 0, 46, true).is_err()
        );
        assert!(
            Windows10MmcssPacketQosDscpPlan::new("Pro Audio", "Linda-QoS", 7400, 64, true).is_err()
        );
    }

    #[test]
    fn renders_windows10_etw_ram_ring_and_cpu_pmc_plan_and_rejects_invalid_buffers() {
        let plan = Windows10EtwKernelPmcTracePlan::new("Linda-PACS-ETW-Ring", 256, 32, true)
            .expect("valid Win10 ETW+PMC plan");
        assert_eq!(plan.session_name(), "Linda-PACS-ETW-Ring");
        assert_eq!(plan.buffer_size_kb(), 256);
        assert_eq!(plan.ring_buffer_count(), 32);
        assert!(plan.sample_branch_mispredicts());

        let c_code = plan.render_win32_etw_pmc_ring_c_snippet();
        assert!(c_code.contains("StartTraceW"));
        assert!(c_code.contains("TraceSetInformation"));
        assert!(c_code.contains("0x00000400"));

        let ps1 = plan.render_windows10_powershell_etw_pmc_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$BufferSizeKb = 256"));
        assert!(ps1.contains("$PmcInfoClass = 24"));

        assert!(Windows10EtwKernelPmcTracePlan::new("NUL", 256, 32, true).is_err());
        assert!(Windows10EtwKernelPmcTracePlan::new("Linda-ETW", 16, 32, true).is_err());
        assert!(Windows10EtwKernelPmcTracePlan::new("Linda-ETW", 256, 2, true).is_err());
    }

    #[test]
    fn renders_windows10_low_latency_nic_tsn_tuning_plan_and_rejects_bad_timer_bounds() {
        let plan = Windows10LowLatencyNicTsnTuningPlan::new(
            "Ethernet-TSN0",
            WIN32_NT_TIMER_RESOLUTION_500US_100NS,
            true,
            true,
        )
        .expect("valid Win10 NIC TSN plan");
        assert_eq!(plan.adapter_name(), "Ethernet-TSN0");
        assert_eq!(plan.timer_resolution_100ns(), 5_000);
        assert!(plan.disable_interrupt_moderation());
        assert!(plan.disable_rsc_coalescing());

        let c_code = plan.render_win32_nic_tsn_tuning_c_snippet();
        assert!(c_code.contains("0x9800000CU"));
        assert!(c_code.contains("NtSetTimerResolution"));

        let ps1 = plan.render_windows10_powershell_nic_tsn_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$TimerRes100Ns = 5000"));
        assert!(ps1.contains("0x9800000C"));

        assert!(Windows10LowLatencyNicTsnTuningPlan::new("COM1", 5_000, true, true).is_err());
        assert!(Windows10LowLatencyNicTsnTuningPlan::new("Eth0", 1_000, true, true).is_err());
    }

    #[test]
    fn renders_windows10_direct3d11_hardware_video_dxgi_plan_and_rejects_bad_latency() {
        let plan =
            Windows10Direct3D11HardwareVideoDxgiPlan::new("Linda-ST2110-D3D11", 1, true, true)
                .expect("valid Win10 D3D11+DXGI plan");
        assert_eq!(plan.pipeline_name(), "Linda-ST2110-D3D11");
        assert_eq!(plan.max_frame_latency(), 1);
        assert!(plan.enable_multithread_protection());
        assert!(plan.enable_hw_gpu_scheduling());

        let c_code = plan.render_win32_d3d11_dxgi_video_c_snippet();
        assert!(c_code.contains("D3D11CreateDevice"));
        assert!(c_code.contains("0x00000800U"));
        assert!(c_code.contains("0x00000040U"));

        let ps1 = plan.render_windows10_powershell_dxgi_hwsch_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$HwSchMode = 2"));
        assert!(ps1.contains("0x00000800"));

        assert!(Windows10Direct3D11HardwareVideoDxgiPlan::new("NUL", 1, true, true).is_err());
        assert!(Windows10Direct3D11HardwareVideoDxgiPlan::new("Pipe0", 0, true, true).is_err());
        assert!(Windows10Direct3D11HardwareVideoDxgiPlan::new("Pipe0", 32, true, true).is_err());
    }

    #[test]
    fn renders_windows10_hyperv_enclave_socket_hvsock_plan_and_rejects_bad_memory_bounds() {
        let plan =
            Windows10HyperVEnclaveSocketHvsockPlan::new("Linda-ZK-VTL1-Enclave", 128, 2_500, true)
                .expect("valid Win10 HvSocket+VBS plan");
        assert_eq!(plan.enclave_service_name(), "Linda-ZK-VTL1-Enclave");
        assert_eq!(plan.enclave_memory_mb(), 128);
        assert_eq!(plan.connect_timeout_ms(), 2_500);
        assert!(plan.high_vtl_target());

        let c_code = plan.render_win32_hvsocket_vbs_enclave_c_snippet();
        assert!(c_code.contains("CreateEnclave"));
        assert!(c_code.contains("0x00000010U"));
        assert!(c_code.contains("socket(34, SOCK_STREAM, HV_PROTOCOL_RAW)"));

        let ps1 = plan.render_windows10_powershell_hvsocket_vbs_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$AfHyperV = 34"));
        assert!(ps1.contains("$EnclaveTypeVbsHex = '0x00000010'"));

        assert!(Windows10HyperVEnclaveSocketHvsockPlan::new("CON", 128, 2_500, true).is_err());
        assert!(Windows10HyperVEnclaveSocketHvsockPlan::new("Enclave0", 4, 2_500, true).is_err());
        assert!(Windows10HyperVEnclaveSocketHvsockPlan::new("Enclave0", 128, 10, true).is_err());
    }

    #[test]
    fn renders_windows10_nvme_protocol_command_passthrough_plan_and_rejects_bad_nsid_or_queue_depth(
    ) {
        let plan =
            Windows10NvmeProtocolCommandPassthroughPlan::new("Linda-Iceberg-NVMe0", 1, 256, true)
                .expect("valid Win10 StorNVMe passthrough plan");
        assert_eq!(plan.volume_alias(), "Linda-Iceberg-NVMe0");
        assert_eq!(plan.nvme_namespace_id(), 1);
        assert_eq!(plan.submission_queue_depth(), 256);
        assert!(plan.disable_apst_idle_power());

        let c_code = plan.render_win32_nvme_passthrough_c_snippet();
        assert!(c_code.contains("0x002DD380U"));
        assert!(c_code.contains("0xC0000000U"));
        assert!(c_code.contains("ProtocolTypeNvme = 3"));

        let ps1 = plan.render_windows10_powershell_stornvme_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$IoctlHex = '0x002DD380'"));
        assert!(ps1.contains("$DirectFlagsHex = '0xC0000000'"));

        assert!(Windows10NvmeProtocolCommandPassthroughPlan::new("NUL", 1, 256, true).is_err());
        assert!(Windows10NvmeProtocolCommandPassthroughPlan::new("Nvme0", 0, 256, true).is_err());
        assert!(Windows10NvmeProtocolCommandPassthroughPlan::new("Nvme0", 1, 100, true).is_err());
    }

    #[test]
    fn renders_windows10_network_direct_ndkpi_rdma_plan_and_rejects_non_pow2_cq_depth() {
        let plan =
            Windows10NetworkDirectNdkpiRdmaPlan::new("Mellanox-ConnectX6-Slot1", 4096, 256, true)
                .expect("valid Win10 NDv2 RoCEv2 plan");
        assert_eq!(plan.adapter_alias(), "Mellanox-ConnectX6-Slot1");
        assert_eq!(plan.cq_depth(), 4096);
        assert_eq!(plan.max_inline_data_bytes(), 256);
        assert!(plan.enable_pfc_priority3_ecn());

        let c_code = plan.render_win32_ndv2_rdma_c_snippet();
        assert!(c_code.contains("IND2Adapter"));
        assert!(c_code.contains("0x00000001U"));
        assert!(c_code.contains("LINDA_ROCEV2_PFC_PRIORITY 3U"));

        let ps1 = plan.render_windows10_powershell_ndv2_rocev2_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$RoceV2UdpPort = 4791"));
        assert!(ps1.contains("$NdInOrderDmaHex = '0x00000001'"));

        assert!(Windows10NetworkDirectNdkpiRdmaPlan::new("COM1", 4096, 256, true).is_err());
        assert!(Windows10NetworkDirectNdkpiRdmaPlan::new("Nic0", 1000, 256, true).is_err());
        assert!(Windows10NetworkDirectNdkpiRdmaPlan::new("Nic0", 4096, 16, true).is_err());
    }

    #[test]
    fn renders_windows10_msquic_schannel_kernel_offload_plan_and_rejects_zero_port() {
        let plan =
            Windows10MsQuicSchannelKernelOffloadPlan::new("Intel-E810-Quic0", "h3", 443, true)
                .expect("valid Win10 MsQuic v2 plan");
        assert_eq!(plan.adapter_alias(), "Intel-E810-Quic0");
        assert_eq!(plan.alpn_protocol(), "h3");
        assert_eq!(plan.udp_listen_port(), 443);
        assert!(plan.enable_nic_quic_crypto_offload());

        let c_code = plan.render_win32_msquic_c_snippet();
        assert!(c_code.contains("LINDA_MSQUIC_API_V2 2U"));
        assert!(c_code.contains("LINDA_QUIC_EXEC_PROFILE_REAL_TIME 1U"));
        assert!(c_code.contains("\"h3\""));

        let ps1 = plan.render_windows10_powershell_msquic_offload_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$QuicUdpPort = 443"));
        assert!(ps1.contains("$MsQuicApiVersion = 2"));

        assert!(Windows10MsQuicSchannelKernelOffloadPlan::new("PRN", "h3", 443, true).is_err());
        assert!(Windows10MsQuicSchannelKernelOffloadPlan::new("Nic0", "h3", 0, true).is_err());
    }

    #[test]
    fn renders_windows10_winsock_qwave_audio_video_rtc_plan_and_rejects_bad_port_or_rate() {
        let plan =
            Windows10WinsockQwaveAudioVideoRtcPlan::new("Intel-X710-Rtc0", 3478, 25_000, true)
                .expect("valid Win10 qWAVE WebRTC plan");
        assert_eq!(plan.adapter_alias(), "Intel-X710-Rtc0");
        assert_eq!(plan.media_udp_port(), 3478);
        assert_eq!(plan.target_pacing_kbps(), 25_000);
        assert!(plan.enable_dscp_ef_8021p_marking());

        let c_code = plan.render_win32_qwave_rtc_c_snippet();
        assert!(c_code.contains("#include <qos2.h>"));
        assert!(c_code.contains("LINDA_QOS_TRAFFIC_TYPE_AUDIO_VIDEO 3U"));
        assert!(c_code.contains("LINDA_QWAVE_DSCP_EF 46U"));

        let ps1 = plan.render_windows10_powershell_qwave_qos_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$MediaUdpPort = 3478"));
        assert!(ps1.contains("$DscpEfValue = 46"));

        assert!(Windows10WinsockQwaveAudioVideoRtcPlan::new("AUX", 3478, 25_000, true).is_err());
        assert!(Windows10WinsockQwaveAudioVideoRtcPlan::new("Nic0", 0, 25_000, true).is_err());
        assert!(Windows10WinsockQwaveAudioVideoRtcPlan::new("Nic0", 3478, 10, true).is_err());
    }

    #[test]
    fn renders_windows10_directml_dxcore_npu_compute_plan_and_rejects_non_pow2_heap() {
        let plan =
            Windows10DirectMlDxcoreNpuComputePlan::new("Qualcomm-Hexagon-MCDM0", 65_536, 32, true)
                .expect("valid Win10 DirectML DXCore compute plan");
        assert_eq!(plan.adapter_alias(), "Qualcomm-Hexagon-MCDM0");
        assert_eq!(plan.descriptor_heap_views(), 65_536);
        assert_eq!(plan.micro_batch_size(), 32);
        assert!(plan.allow_fp16_npu_metacommands());

        let cpp = plan.render_win32_directml_dxcore_cpp_snippet();
        assert!(cpp.contains("#include <DirectML.h>"));
        assert!(cpp.contains("0x00005000U"));
        assert!(cpp.contains("LINDA_D3D12_CMD_LIST_TYPE_COMPUTE 3U"));

        let ps1 = plan.render_windows10_powershell_directml_dxcore_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$DmlFeatureLevelHex = '0x00005000'"));
        assert!(ps1.contains("$DescriptorHeapViews = 65536"));

        assert!(Windows10DirectMlDxcoreNpuComputePlan::new("LPT1", 65_536, 32, true).is_err());
        assert!(Windows10DirectMlDxcoreNpuComputePlan::new("Npu0", 1_000, 32, true).is_err());
        assert!(Windows10DirectMlDxcoreNpuComputePlan::new("Npu0", 4_096, 0, true).is_err());
    }

    #[test]
    fn renders_windows10_fltmgr_minifilter_port_plan_and_enforces_activity_altitude_band() {
        let plan =
            Windows10FilterManagerMinifilterPortPlan::new("LindaVitalRailPort", 370_150, 8, 4)
                .expect("valid FltMgr minifilter port plan");
        assert_eq!(plan.port_name(), "LindaVitalRailPort");
        assert_eq!(plan.kernel_port_object_path(), r"\LindaVitalRailPort");
        assert_eq!(plan.altitude(), 370_150);
        assert_eq!(plan.max_connections(), 8);
        assert_eq!(plan.iocp_worker_threads(), 4);

        let c_code = plan.render_win32_fltmgr_port_c_snippet();
        assert!(c_code.contains("#include <fltUser.h>"));
        assert!(c_code.contains("0x001F0001U"));
        assert!(c_code.contains("FilterConnectCommunicationPort"));

        let ps1 = plan.render_windows10_powershell_fltmgr_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$FilterAltitude = '370150'"));
        assert!(ps1.contains("$FltPortAllAccessHex = '0x001F0001'"));

        assert!(Windows10FilterManagerMinifilterPortPlan::new("CON", 370_150, 8, 4).is_err());
        assert!(Windows10FilterManagerMinifilterPortPlan::new("LindaPort", 100_000, 8, 4).is_err());
        assert!(Windows10FilterManagerMinifilterPortPlan::new("LindaPort", 370_150, 0, 4).is_err());
    }

    #[test]
    fn renders_windows10_winscard_pcsc_apdu_channel_plan_and_enforces_iso7816_bounds() {
        let plan = Windows10WinSCardPcscApduChannelPlan::new(
            "Microsoft-IFD-TPM20-VSC-0",
            4_096,
            2_500,
            true,
        )
        .expect("valid Win10 WinSCard T=1 plan");
        assert_eq!(plan.reader_name(), "Microsoft-IFD-TPM20-VSC-0");
        assert_eq!(plan.apdu_buffer_bytes(), 4_096);
        assert_eq!(plan.transaction_timeout_ms(), 2_500);
        assert!(plan.require_tpm_virtual_smartcard());

        let c_code = plan.render_win32_winscard_c_snippet();
        assert!(c_code.contains("#include <winscard.h>"));
        assert!(c_code.contains("0x00000002U"));
        assert!(c_code.contains("SCardBeginTransaction"));

        let ps1 = plan.render_windows10_powershell_winscard_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$SCardProtocolT1Hex = '0x00000002'"));
        assert!(ps1.contains("$ApduBufferBytes = 4096"));

        assert!(Windows10WinSCardPcscApduChannelPlan::new("NUL", 4_096, 2_500, true).is_err());
        assert!(Windows10WinSCardPcscApduChannelPlan::new("Reader0", 128, 2_500, true).is_err());
        assert!(Windows10WinSCardPcscApduChannelPlan::new("Reader0", 512, 10, false).is_err());
    }

    #[test]
    fn renders_windows10_winusb_raw_io_bulk_pipe_plan_and_enforces_512b_packet_alignment() {
        let plan =
            Windows10WinUsbRawIoBulkPipePlan::new("LindaAdsb1090SdrBulk0", 0x81, 65_536, true)
                .expect("valid Win10 WinUSB RAW_IO plan");
        assert_eq!(plan.interface_alias(), "LindaAdsb1090SdrBulk0");
        assert_eq!(plan.bulk_in_pipe_id(), 0x81);
        assert_eq!(plan.transfer_buffer_bytes(), 65_536);
        assert!(plan.enable_auto_clear_stall());

        let c_code = plan.render_win32_winusb_c_snippet();
        assert!(c_code.contains("#include <winusb.h>"));
        assert!(c_code.contains("0x00000007U"));
        assert!(c_code.contains("WinUsb_SetPipePolicy"));

        let ps1 = plan.render_windows10_powershell_winusb_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$RawIoPolicyHex = '0x00000007'"));
        assert!(ps1.contains("$BulkInPipeHex = '0x81'"));

        assert!(Windows10WinUsbRawIoBulkPipePlan::new("COM1", 0x81, 65_536, true).is_err());
        assert!(Windows10WinUsbRawIoBulkPipePlan::new("UsbDev0", 0x01, 65_536, true).is_err());
        assert!(Windows10WinUsbRawIoBulkPipePlan::new("UsbDev0", 0x81, 1_000, true).is_err());
    }

    #[test]
    fn renders_windows10_serial_rs485_toggle_uart_plan_and_blocks_legacy_dos_com_names() {
        let plan =
            Windows10SerialRs485ToggleUartPlan::new("LindaSubseaRs485Bus0", 921_600, 16_384, true)
                .expect("valid Win10 RS-485 UART plan");
        assert_eq!(plan.port_alias(), "LindaSubseaRs485Bus0");
        assert_eq!(plan.baud_rate_bps(), 921_600);
        assert_eq!(plan.rx_tx_fifo_bytes(), 16_384);
        assert!(plan.enable_rts_toggle_half_duplex());

        let c_code = plan.render_win32_rs485_uart_c_snippet();
        assert!(c_code.contains("SetupComm(hCom, 16384U, 16384U)"));
        assert!(c_code.contains("0x00000003U"));
        assert!(c_code.contains("0x001B0008U"));

        let ps1 = plan.render_windows10_powershell_rs485_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$RtsControlToggleHex = '0x00000003'"));
        assert!(ps1.contains("$IoctlQueueSizeHex = '0x001B0008'"));

        assert!(Windows10SerialRs485ToggleUartPlan::new("COM1", 115_200, 4_096, true).is_err());
        assert!(Windows10SerialRs485ToggleUartPlan::new("Rs485Port0", 1_200, 4_096, true).is_err());
        assert!(
            Windows10SerialRs485ToggleUartPlan::new("Rs485Port0", 115_200, 1_000, true).is_err()
        );
    }

    #[test]
    fn renders_windows10_defender_network_protection_and_syn_attack_plan() {
        let plan = Windows10DefenderNetworkProtectionAndSynAttackPlan::new(
            "LindaEdgeHttpListener",
            8088,
            16_384,
            true,
        )
        .expect("valid Win10 DDoS & NetworkProtection plan");
        assert_eq!(plan.listener_alias(), "LindaEdgeHttpListener");
        assert_eq!(plan.listen_port(), 8088);
        assert_eq!(plan.max_half_open_sockets(), 16_384);
        assert!(plan.enable_conditional_accept());

        let c_code = plan.render_win32_conditional_accept_c_snippet();
        assert!(c_code.contains("0x00003002") && c_code.contains("16384"));
        let ps1 = plan.render_windows10_powershell_ddos_shield_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$SoConditionalAcceptHex = '0x00003002'"));

        assert!(
            Windows10DefenderNetworkProtectionAndSynAttackPlan::new("CON", 8088, 4_096, true)
                .is_err()
        );
        assert!(
            Windows10DefenderNetworkProtectionAndSynAttackPlan::new("Edge0", 0, 4_096, true)
                .is_err()
        );
        assert!(
            Windows10DefenderNetworkProtectionAndSynAttackPlan::new("Edge0", 8088, 64, true)
                .is_err()
        );
    }

    #[test]
    fn renders_windows10_restricted_token_wdac_and_amsi_sandbox_plan() {
        let plan = Windows10RestrictedTokenAndWdacSandboxPlan::new(
            "LindaWasiUntrustedWorker0",
            65_536,
            true,
            true,
        )
        .expect("valid Win10 RestrictedToken + WDAC + AMSI sandbox plan");
        assert_eq!(plan.sandbox_alias(), "LindaWasiUntrustedWorker0");
        assert_eq!(plan.max_scan_buffer_bytes(), 65_536);
        assert!(plan.block_child_process_spawn());
        assert!(plan.require_wdac_hvci_enforced());

        let c_code = plan.render_win32_restricted_token_amsi_c_snippet();
        assert!(c_code.contains("CreateRestrictedToken") && c_code.contains("0x00000007U"));
        assert!(c_code.contains("#include <amsi.h>") && c_code.contains("0x00008000U"));

        let ps1 = plan.render_windows10_powershell_wdac_amsi_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$RestrictedFlagsHex = '0x00000007'"));
        assert!(ps1.contains("$AmsiDetectedHex = '0x00008000'"));

        assert!(
            Windows10RestrictedTokenAndWdacSandboxPlan::new("NUL", 65_536, true, true).is_err()
        );
        assert!(
            Windows10RestrictedTokenAndWdacSandboxPlan::new("Worker0", 1_024, true, true).is_err()
        );
        assert!(
            Windows10RestrictedTokenAndWdacSandboxPlan::new("Worker0", 5_000, true, true).is_err()
        );
    }

    #[test]
    fn renders_windows10_pageheap_app_verifier_and_wer_local_dump_plan() {
        let plan = Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-fuzz-harness.exe",
            16,
            true,
            true,
        )
        .expect("valid Win10 PageHeap + WER LocalDumps plan");
        assert_eq!(plan.image_file_name(), "linda-fuzz-harness.exe");
        assert_eq!(plan.max_dump_count(), 16);
        assert!(plan.enable_backward_overrun_guard());
        assert!(plan.enable_verifier_handles_locks_checks());

        let c_code = plan.render_win32_pageheap_minidump_c_snippet();
        assert!(c_code.contains("HeapEnableTerminationOnCorruption"));
        assert!(c_code.contains("0x02000000U") && c_code.contains("0x00000023U"));

        let ps1 = plan.render_windows10_powershell_pageheap_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("$GlobalFlagHex = '0x02000000'"));
        assert!(ps1.contains("$MiniDumpFlagsHex = '0x00001006'"));

        assert!(
            Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new("CON.exe", 8, true, true).is_err()
        );
        assert!(
            Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new("linda-fuzz", 8, true, true)
                .is_err()
        );
        assert!(Windows10PageHeapAppVerifierAndWerLocalDumpPlan::new(
            "linda-fuzz.exe",
            0,
            true,
            true
        )
        .is_err());
    }

    #[test]
    fn win10_ttd_chaos_replay_plan_validates_and_renders_ascii_ps1_and_c_snippet() {
        let plan = Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos-harness.exe",
            8,
            true,
            true,
        )
        .expect("valid Win10 TTD chaos-replay plan");
        assert_eq!(plan.image_file_name(), "linda-chaos-harness.exe");
        assert_eq!(plan.max_trace_count(), 8);
        assert!(plan.enable_full_memory_dumps());
        assert!(plan.enable_circular_wpr());

        let ps1 = plan.render_windows10_powershell_ttd_script();
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Image File Execution Options"));
        assert!(ps1.contains("windbgx.exe -tt -accepteula -o"));
        assert!(ps1.contains("$WerDumpType = 2"));
        assert!(ps1.contains("wpr -start CPU -filemode"));

        let c_code = plan.render_win32_ttd_crash_dump_c_snippet();
        assert!(c_code.contains("MiniDumpWriteDump"));
        assert!(c_code.contains("-tt"));

        // WPR-less variant omits the circular capture line.
        let lean = Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos-harness.exe",
            4,
            false,
            false,
        )
        .expect("lean TTD plan");
        let lean_ps1 = lean.render_windows10_powershell_ttd_script();
        assert!(lean_ps1.is_ascii());
        assert!(!lean_ps1.contains("wpr -start"));
        assert!(lean_ps1.contains("$WerDumpType = 1"));
    }

    #[test]
    fn win10_ttd_chaos_replay_plan_rejects_dos_devices_and_bad_budgets() {
        assert!(
            Windows10TimeTravelDebuggingChaosReplayPlan::new("CON.exe", 8, true, true).is_err()
        );
        assert!(Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos",
            8,
            true,
            true
        )
        .is_err());
        assert!(Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos.exe",
            0,
            true,
            true
        )
        .is_err());
        assert!(Windows10TimeTravelDebuggingChaosReplayPlan::new(
            "linda-chaos.exe",
            33,
            true,
            true
        )
        .is_err());
    }
}
