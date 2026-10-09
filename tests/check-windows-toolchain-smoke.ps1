# Smoke tests for `tools/check-windows-toolchain.ps1`.
#
# The checker is run as a child PowerShell process over a fake machine: Visual
# Studio installations laid out as `<root>\<version>\<edition>` and a Windows SDK
# with `ucrt` and `um` folders, all under a temporary directory, plus a stand-in
# for `vswhere.exe` that lists them. Every outcome is therefore reproducible
# without Visual Studio and without touching the real environment.
#
# The scenarios mirror the two ways `rustc` finds the toolchain:
#   * Developer prompt (`VCINSTALLDIR` set): it uses PATH and LIB as inherited.
#   * Regular shell: it ignores LIB, takes the newest installation that has a
#     `link.exe`, and the newest Windows SDK folders.
$ErrorActionPreference = 'Stop'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$checkerPath = Join-Path $repositoryRoot 'tools/check-windows-toolchain.ps1'
if (-not (Test-Path -LiteralPath $checkerPath)) {
    throw "The toolchain checker is missing: $checkerPath"
}

# The host that is running this file, so the child process is the same shell.
$shellPath = (Get-Process -Id $PID).Path
$currentStage = 'building the fake machine'

$fixture = Join-Path ([System.IO.Path]::GetTempPath()) ('linda-toolchain-' + [System.Guid]::NewGuid().ToString('N'))
$visualStudioRoot = Join-Path $fixture 'Microsoft Visual Studio'
$kitsRoot = Join-Path $fixture 'Windows Kits\10'

$ToolsetLibraries = @('msvcrt.lib', 'vcruntime.lib', 'oldnames.lib')
$UcrtLibraries = @('ucrt.lib', 'libucrt.lib')
$UmLibraries = @('kernel32.lib', 'userenv.lib', 'ws2_32.lib', 'ntdll.lib', 'dbghelp.lib')

# Variables the checker reads. They are cleared for every run so that the result
# does not depend on the shell this test happens to be started from; PATH is only
# replaced when a scenario asks for it.
$ControlledVariables = @('VCINSTALLDIR', 'VCToolsVersion', 'VSCMD_ARG_TGT_ARCH', 'LIB')

function New-FixtureFile([string]$Path) {
    $directory = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Path $directory -Force | Out-Null
    }
    New-Item -ItemType File -Path $Path -Force | Out-Null
}

function New-FixtureDirectory([string]$Path) {
    New-Item -ItemType Directory -Path $Path -Force | Out-Null
}

function Reset-Fixture {
    foreach ($path in @($visualStudioRoot, $kitsRoot, (Join-Path $fixture 'fake-vswhere.ps1'))) {
        if (Test-Path -LiteralPath $path) {
            Remove-Item -LiteralPath $path -Recurse -Force
        }
    }
}

# One Visual Studio installation. By default it is complete: a default-toolset
# file, a `link.exe` and the three toolset libraries.
function New-FakeInstance {
    param(
        [string]$Major,
        [string]$Edition,
        [string]$Toolset = '14.99.0',
        [switch]$NoToolset,
        [switch]$NoLinker,
        [switch]$NoLibraries
    )
    $path = Join-Path (Join-Path $visualStudioRoot $Major) $Edition
    New-FixtureFile (Join-Path $path 'Common7\Tools\VsDevCmd.bat')
    $toolsetPath = Join-Path $path ('VC\Tools\MSVC\' + $Toolset)
    $linkDirectory = Join-Path $toolsetPath 'bin\Hostx64\x64'
    $libDirectory = Join-Path $toolsetPath 'lib\x64'
    if (-not $NoToolset) {
        $defaultFile = Join-Path $path 'VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt'
        New-FixtureFile $defaultFile
        Set-Content -LiteralPath $defaultFile -Value $Toolset
        if ($NoLinker) {
            New-FixtureDirectory $linkDirectory
        } else {
            New-FixtureFile (Join-Path $linkDirectory 'link.exe')
        }
        if ($NoLibraries) {
            New-FixtureDirectory $libDirectory
        } else {
            foreach ($name in $ToolsetLibraries) {
                New-FixtureFile (Join-Path $libDirectory $name)
            }
        }
    }
    return [pscustomobject]@{
        Path          = $path
        LinkDirectory = $linkDirectory
        LibDirectory  = $libDirectory
    }
}

# The Windows SDK: a `ucrt` folder and, unless asked otherwise, an `um` folder.
function New-FakeSdk {
    param([switch]$NoUm)
    $base = Join-Path $kitsRoot 'Lib\10.99.0.0'
    foreach ($name in $UcrtLibraries) {
        New-FixtureFile (Join-Path $base ('ucrt\x64\' + $name))
    }
    if (-not $NoUm) {
        foreach ($name in $UmLibraries) {
            New-FixtureFile (Join-Path $base ('um\x64\' + $name))
        }
    }
    return [pscustomobject]@{
        UcrtLib = (Join-Path $base 'ucrt\x64')
        UmLib   = (Join-Path $base 'um\x64')
    }
}

# A stand-in for vswhere.exe: a script that prints the JSON vswhere would.
function New-FakeVsWhere($Installations) {
    $entries = @($Installations | ForEach-Object {
            [ordered]@{
                installationPath    = $_.Path
                installationVersion = $_.Version
                displayName         = $_.Name
                isComplete          = $true
                isPrerelease        = $_.Prerelease
            }
        })
    $json = ConvertTo-Json -InputObject $entries -Depth 4
    $script = Join-Path $fixture 'fake-vswhere.ps1'
    Set-Content -LiteralPath $script -Value ("Write-Output '" + $json.Replace("'", "''") + "'")
    return $script
}

function Initialize-Healthy {
    Reset-Fixture
    $instance = New-FakeInstance -Major '18' -Edition 'Insiders' -Toolset '14.51.0'
    $sdk = New-FakeSdk
    return [pscustomobject]@{
        Instance    = $instance
        Sdk         = $sdk
        CompleteLib = (@($instance.LibDirectory, $sdk.UcrtLib, $sdk.UmLib) -join ';')
    }
}

# The newest installation has a linker but (depending on the switches) no
# libraries or no linker; an older one is complete. The stand-in vswhere lists both.
function Initialize-TwoInstallations([switch]$NewestWithoutLinker) {
    Reset-Fixture
    if ($NewestWithoutLinker) {
        $newest = New-FakeInstance -Major '18' -Edition 'Insiders' -Toolset '14.51.0' -NoLinker -NoLibraries
    } else {
        $newest = New-FakeInstance -Major '18' -Edition 'Insiders' -Toolset '14.51.0' -NoLibraries
    }
    $healthy = New-FakeInstance -Major '18' -Edition 'BuildTools' -Toolset '14.44.0'
    New-FakeSdk | Out-Null
    $vswhere = New-FakeVsWhere @(
        @{ Path = $newest.Path; Version = '18.11.0.0'; Name = 'Visual Studio Community 2026 Insiders'; Prerelease = $true },
        @{ Path = $healthy.Path; Version = '18.10.2.0'; Name = 'Visual Studio BuildTools 2026'; Prerelease = $false }
    )
    return [pscustomobject]@{
        Newest  = $newest
        Healthy = $healthy
        VsWhere = $vswhere
    }
}

# What a Developer prompt would hold: VCINSTALLDIR, the linker on PATH (or not)
# and the LIB the scenario wants.
function Get-DeveloperEnvironment($Instance, [string]$Lib, [bool]$LinkOnPath = $true) {
    $pathValue = $env:SystemRoot + '\System32'
    if ($LinkOnPath) {
        $pathValue = $Instance.LinkDirectory + ';' + $env:PATH
    }
    return @{
        VCINSTALLDIR = ($Instance.Path + '\VC\')
        PATH         = $pathValue
        LIB          = $Lib
    }
}

function Invoke-Checker {
    param(
        [hashtable]$Environment,
        [string[]]$Arguments
    )

    $saved = @{}
    foreach ($name in ($ControlledVariables + 'PATH')) {
        $saved[$name] = [System.Environment]::GetEnvironmentVariable($name)
    }
    $previousPreference = $ErrorActionPreference
    try {
        foreach ($name in $ControlledVariables) {
            $value = $null
            if ($Environment.ContainsKey($name)) {
                $value = $Environment[$name]
            }
            [System.Environment]::SetEnvironmentVariable($name, $value)
        }
        if ($Environment.ContainsKey('PATH')) {
            [System.Environment]::SetEnvironmentVariable('PATH', $Environment['PATH'])
        }
        $childArguments = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $checkerPath,
            '-ToolchainOnly', '-Architecture', 'x64',
            '-VisualStudioRoot', $visualStudioRoot, '-WindowsKitsRoot', $kitsRoot
        ) + $Arguments
        # Native stderr must not turn into a terminating error here: the point
        # is to read whatever the child printed.
        $ErrorActionPreference = 'Continue'
        $output = & $shellPath @childArguments 2>&1 | Out-String
        return @{ ExitCode = $LASTEXITCODE; Output = $output }
    } finally {
        $ErrorActionPreference = $previousPreference
        foreach ($name in $saved.Keys) {
            [System.Environment]::SetEnvironmentVariable($name, $saved[$name])
        }
    }
}

function Assert-Checker {
    param(
        [string]$Stage,
        [int]$ExpectedExitCode,
        [string[]]$ExpectedOutput = @(),
        [hashtable]$Environment = @{},
        [string[]]$Arguments = @()
    )

    $script:currentStage = $Stage
    $result = Invoke-Checker -Environment $Environment -Arguments $Arguments
    if ($result.ExitCode -ne $ExpectedExitCode) {
        throw ("stage '{0}': expected exit code {1}, got {2}. Output: {3}" -f $Stage, $ExpectedExitCode, $result.ExitCode, $result.Output.Trim())
    }
    foreach ($text in $ExpectedOutput) {
        if ($result.Output -notmatch [regex]::Escape($text)) {
            throw ("stage '{0}': output does not mention '{1}'. Output: {2}" -f $Stage, $text, $result.Output.Trim())
        }
    }
}

try {
    # --- Developer prompt: rustc uses PATH and LIB exactly as they are ---------

    $state = Initialize-Healthy
    Assert-Checker -Stage 'developer prompt: a complete LIB passes' -ExpectedExitCode 0 `
        -ExpectedOutput @('Developer prompt', 'resolves every library') `
        -Environment (Get-DeveloperEnvironment $state.Instance $state.CompleteLib)

    # The motivating failure: msvcrt.lib is not there. The report names it and
    # prints the command that installs the toolset in that installation.
    $state = Initialize-Healthy
    Remove-Item -LiteralPath (Join-Path $state.Instance.LibDirectory 'msvcrt.lib') -Force
    Assert-Checker -Stage 'developer prompt: a missing msvcrt.lib fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('msvcrt.lib', 'modify --installPath', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64') `
        -Environment (Get-DeveloperEnvironment $state.Instance $state.CompleteLib)

    # The installation is complete and LIB is what is wrong: the report says so
    # and prints the LIB that fixes the prompt.
    $state = Initialize-Healthy
    Assert-Checker -Stage 'developer prompt: a LIB without the SDK fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('kernel32.lib', 'this prompt is what is wrong', 'regular PowerShell', 'set LIB=') `
        -Environment (Get-DeveloperEnvironment $state.Instance $state.Instance.LibDirectory)

    # No LIB at all is reported as such, not as nine missing files.
    $state = Initialize-Healthy
    Assert-Checker -Stage 'developer prompt: an empty LIB fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('LIB is empty') `
        -Environment (Get-DeveloperEnvironment $state.Instance '')

    # VCINSTALLDIR says Developer prompt but the linker is nowhere on PATH.
    $state = Initialize-Healthy
    Assert-Checker -Stage 'developer prompt: no link.exe on PATH fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('link.exe is not on PATH') `
        -Environment (Get-DeveloperEnvironment $state.Instance $state.CompleteLib $false)

    # --- Regular shell: rustc ignores LIB and finds Visual Studio itself ---------

    $state = Initialize-Healthy
    Assert-Checker -Stage 'regular shell: a complete installation passes' -ExpectedExitCode 0 `
        -ExpectedOutput @('regular (VCINSTALLDIR is not set)', 'resolves every library')

    $state = Initialize-Healthy
    Remove-Item -LiteralPath (Join-Path $state.Instance.LibDirectory 'msvcrt.lib') -Force
    Assert-Checker -Stage 'regular shell: a missing msvcrt.lib fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('msvcrt.lib', 'modify --installPath', $state.Instance.Path)

    # An installation without the toolset component at all.
    Reset-Fixture
    New-FakeInstance -Major '18' -Edition 'Insiders' -NoToolset | Out-Null
    New-FakeSdk | Out-Null
    Assert-Checker -Stage 'regular shell: an installation without the toolset fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('no MSVC toolset installed', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', 'modify --installPath')

    # Nothing installed: the report offers the full winget line.
    Reset-Fixture
    New-FakeSdk | Out-Null
    Assert-Checker -Stage 'regular shell: no Visual Studio fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('no Visual Studio installation was found', 'winget install --id Microsoft.VisualStudio.2022.BuildTools')

    # A partial Windows SDK: the ucrt folder is there but the um one is not.
    Reset-Fixture
    New-FakeInstance -Major '18' -Edition 'Insiders' | Out-Null
    New-FakeSdk -NoUm | Out-Null
    Assert-Checker -Stage 'regular shell: an SDK without um fails' -ExpectedExitCode 1 `
        -ExpectedOutput @('kernel32.lib', 'Microsoft.VisualStudio.Component.Windows11SDK.26100')

    # --- Several installations: rustc takes the newest one that has a link.exe ---

    # The Insiders installation is the newest and has a linker, so rustc picks it
    # and fails on its missing libraries although the older one is healthy.
    $state = Initialize-TwoInstallations
    Assert-Checker -Stage 'two installations: the newest one without libraries is picked' -ExpectedExitCode 1 `
        -ExpectedOutput @('Insiders', 'msvcrt.lib', 'is complete', 'VCToolsVersion') `
        -Arguments @('-VsWherePath', $state.VsWhere)

    # Without a linker the newest installation is skipped and the older one wins.
    $state = Initialize-TwoInstallations -NewestWithoutLinker
    Assert-Checker -Stage 'two installations: one without a linker is skipped' -ExpectedExitCode 0 `
        -ExpectedOutput @('link.exe missing', 'resolves every library') `
        -Arguments @('-VsWherePath', $state.VsWhere)

    # The workaround the report prints: VCToolsVersion makes rustc ignore the
    # installation that does not have that toolset.
    $state = Initialize-TwoInstallations
    Assert-Checker -Stage 'two installations: VCToolsVersion selects the healthy one' -ExpectedExitCode 0 `
        -ExpectedOutput @('VCToolsVersion=14.44.0 is set', 'resolves every library') `
        -Environment @{ VCToolsVersion = '14.44.0' } `
        -Arguments @('-VsWherePath', $state.VsWhere)

    Write-Host 'check-windows-toolchain.ps1 smoke tests passed.'
} catch {
    $message = "Toolchain checker smoke test failed during '$currentStage': $($_.Exception.Message)"
    $escapedMessage = $message.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Output "::error file=tests/check-windows-toolchain-smoke.ps1,title=Toolchain checker smoke test::$escapedMessage"
    throw $message
} finally {
    if (Test-Path -LiteralPath $fixture) {
        Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue
    }
}
