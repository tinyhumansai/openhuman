#!/usr/bin/env pwsh
<#
.SYNOPSIS
  OpenHuman installer for Windows.

.DESCRIPTION
  Intended for:
  irm https://raw.githubusercontent.com/tinyhumansai/openhuman/main/scripts/install.ps1 | iex

  Also works when saved and run directly:
  .\scripts\install.ps1 -DryRun

  MSI installs use the Tauri WiX package (InstallScope perMachine). Per-user
  public properties (MSIINSTALLPERUSER / ALLUSERS=2) conflict with that layout
  and commonly fail with exit 1603 — see tinyhumansai/openhuman#913.

  When the current session is not elevated, msiexec is started with -Verb RunAs
  so Windows shows UAC once (machine install to Program Files).
#>

# --- Script-scoped helpers (unit-tested; safe to dot-source this file) ---

function Get-OpenHumanMsiexecInstallArgumentList {
  <#
  .SYNOPSIS
    Argument list for Start-Process msiexec.exe (no per-user MSI overrides).
  #>
  param(
    [Parameter(Mandatory = $true)]
    [string]$MsiPath
  )
  # Start-Process joins ArgumentList entries into one command line, so preserve spaces by
  # quoting the MSI path explicitly before it is passed to msiexec.
  return @('/i', ('"{0}"' -f $MsiPath), '/qn', '/norestart')
}

function Add-OpenHumanDirectoryToPathValue {
  param(
    [AllowEmptyString()]
    [string]$PathValue,

    [Parameter(Mandatory = $true)]
    [string]$Directory,

    [switch]$ExpandEntries
  )

  $trimCharacters = [char[]]@('\', '/')
  $normalizedDirectory = [Environment]::ExpandEnvironmentVariables($Directory.Trim().Trim('"')).TrimEnd($trimCharacters)
  foreach ($entry in $PathValue -split ';') {
    if ([string]::IsNullOrWhiteSpace($entry)) {
      continue
    }

    $normalizedEntry = $entry.Trim().Trim('"')
    if ($ExpandEntries) {
      $normalizedEntry = [Environment]::ExpandEnvironmentVariables($normalizedEntry)
    }
    $normalizedEntry = $normalizedEntry.TrimEnd($trimCharacters)
    if ([string]::Equals($normalizedEntry, $normalizedDirectory, [StringComparison]::OrdinalIgnoreCase)) {
      return $PathValue
    }
  }

  if ([string]::IsNullOrEmpty($PathValue)) {
    return $Directory
  }

  return "$PathValue;$Directory"
}

function Send-OpenHumanEnvironmentChangeNotification {
  if (-not ('OpenHumanInstallerNativeMethods' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class OpenHumanInstallerNativeMethods
{
    [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
    public static extern IntPtr SendMessageTimeout(
        IntPtr hWnd,
        UInt32 Msg,
        UIntPtr wParam,
        string lParam,
        UInt32 fuFlags,
        UInt32 uTimeout,
        out UIntPtr lpdwResult);
}
'@ | Out-Null
  }

  [UIntPtr]$messageResult = [UIntPtr]::Zero
  $result = [OpenHumanInstallerNativeMethods]::SendMessageTimeout(
    [IntPtr]0xffff,
    [UInt32]0x001A,
    [UIntPtr]::Zero,
    'Environment',
    [UInt32]0x0002,
    [UInt32]5000,
    [ref]$messageResult
  )
  return $result -ne [IntPtr]::Zero
}

function Add-OpenHumanDirectoryToUserPath {
  param(
    [Parameter(Mandatory = $true)]
    [string]$Directory
  )

  $environmentKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
  if (-not $environmentKey) {
    throw 'Could not open the current user environment settings.'
  }

  try {
    try {
      $pathValueKind = $environmentKey.GetValueKind('Path')
    } catch {
      $pathValueKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
    }

    if ($Directory.Contains(';') -or $Directory.Contains('%')) {
      throw "The install directory cannot be stored safely in PATH: $Directory"
    }

    $pathWasAdded = $false
    for ($attempt = 0; $attempt -lt 3; $attempt++) {
      $existingUserPath = [string]$environmentKey.GetValue(
        'Path',
        '',
        [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
      )
      $updatedUserPath = Add-OpenHumanDirectoryToPathValue -PathValue $existingUserPath -Directory $Directory -ExpandEntries:($pathValueKind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString)
      $pathWasAdded = -not [string]::Equals($existingUserPath, $updatedUserPath, [StringComparison]::Ordinal)
      if (-not $pathWasAdded) {
        break
      }

      if ($pathValueKind -notin @(
        [Microsoft.Win32.RegistryValueKind]::String,
        [Microsoft.Win32.RegistryValueKind]::ExpandString
      )) {
        throw "The current user's PATH has an unsupported registry type: $pathValueKind."
      }

      $latestUserPath = [string]$environmentKey.GetValue(
        'Path',
        '',
        [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
      )
      if (-not [string]::Equals($existingUserPath, $latestUserPath, [StringComparison]::Ordinal)) {
        continue
      }
      $environmentKey.SetValue('Path', $updatedUserPath, $pathValueKind)
      break
    }

    if ($pathWasAdded -and [string]::Equals($existingUserPath, $latestUserPath, [StringComparison]::Ordinal) -eq $false) {
      throw "The current user's PATH changed repeatedly while OpenHuman was being added. Please run the installer again."
    }
  } finally {
    $environmentKey.Dispose()
  }

  $env:Path = Add-OpenHumanDirectoryToPathValue -PathValue $env:Path -Directory $Directory
  $notificationError = $null
  try {
    $environmentNotified = Send-OpenHumanEnvironmentChangeNotification
  } catch {
    $environmentNotified = $false
    $notificationError = $_.Exception.Message
  }

  return [pscustomobject]@{
    Added = $pathWasAdded
    Notified = [bool]$environmentNotified
    NotificationError = $notificationError
  }
}

function Test-OpenHumanWindowsProcessElevated {
  <#
  .SYNOPSIS
    True when the current process is running with an administrator token (Windows only).
  #>
  if ($env:OS -ne 'Windows_NT') {
    return $false
  }
  $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
  $principal = [Security.Principal.WindowsPrincipal]::new($identity)
  return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-OpenHumanInstallerExitCodeSucceeded {
  param(
    [Parameter(Mandatory = $true)]
    [int]$ExitCode,

    [Parameter(Mandatory = $true)]
    [ValidateSet("MSI", "EXE")]
    [string]$InstallerType
  )

  return $ExitCode -eq 0 -or ($InstallerType -eq "MSI" -and $ExitCode -in @(1641, 3010))
}

function Assert-OpenHumanInstallerProcessSucceeded {
  <#
  .SYNOPSIS
    Throw when a Windows installer process reports an unsuccessful exit code.
  #>
  param(
    [Parameter(Mandatory = $true)]
    [int]$ExitCode,

    [Parameter(Mandatory = $true)]
    [ValidateSet("MSI", "EXE")]
    [string]$InstallerType
  )

  if (Test-OpenHumanInstallerExitCodeSucceeded -ExitCode $ExitCode -InstallerType $InstallerType) {
    return
  }

  if ($InstallerType -eq "MSI") {
    throw "MSI install failed with exit code $ExitCode."
  }

  throw "Installer exited with code $ExitCode."
}

function Select-OpenHumanWindowsAssetFromRelease {
  <#
  .SYNOPSIS
    Pick the Windows x64 MSI from a GitHub release object, else NSIS exe.
  #>
  param(
    [Parameter(Mandatory = $true)]
    [object]$Release
  )
  $assets = @($Release.assets)
  if (-not $assets -or $assets.Count -eq 0) {
    return $null
  }

  $msi = $assets | Where-Object { $_.name -match 'OpenHuman_.*x64.*\.msi$' } | Select-Object -First 1
  if ($msi) {
    return $msi
  }

  $exe = $assets | Where-Object { $_.name -match 'OpenHuman_.*x64.*\.exe$' } | Select-Object -First 1
  if ($exe) {
    return $exe
  }

  return $null
}

function Get-OpenHumanWindowsArchitecture {
  <#
  .SYNOPSIS
    The machine architecture, lowercase (amd64, arm64, x86, ...).
  .DESCRIPTION
    A 32-bit PowerShell host on 64-bit Windows (SysWOW64) reports
    PROCESSOR_ARCHITECTURE=x86; the machine's own architecture is in
    PROCESSOR_ARCHITEW6432 there. .NET RuntimeInformation is the last resort.
  #>
  $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  if (-not $arch) {
    try {
      $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    } catch {
      $arch = ""
    }
  }
  return "$arch".ToLowerInvariant()
}

function Get-OpenHumanInstalledExecutableCandidates {
  <#
  .SYNOPSIS
    Where the installer looks for OpenHuman.exe once it is installed, most
    likely first for the installer type.
  .DESCRIPTION
    The x64 MSI installs under the native Program Files. In 32-bit PowerShell
    on 64-bit Windows, ProgramFiles points at "Program Files (x86)"; the native
    folder is in ProgramW6432 there (and in 64-bit processes too).
  #>
  param(
    [Parameter(Mandatory = $true)]
    [string]$AssetName
  )
  $programFiles = if ($env:ProgramW6432) { $env:ProgramW6432 } else { $env:ProgramFiles }
  $perMachine = "$programFiles\OpenHuman\OpenHuman.exe"
  $perUser = "$env:LOCALAPPDATA\Programs\OpenHuman\OpenHuman.exe"
  if ($AssetName -like '*.msi') {
    return @($perMachine, $perUser)
  }
  return @($perUser, $perMachine)
}

function Get-OpenHumanGitHubApiHeaders {
  <#
  .SYNOPSIS
    Request headers for the GitHub API: a token from GITHUB_TOKEN or GH_TOKEN
    when one is set, which lifts the 60 requests/hour unauthenticated limit.
  #>
  # No User-Agent here: Windows PowerShell 5.1 refuses it in -Headers, and
  # Invoke-RestMethod sends its own, which GitHub accepts.
  $headers = @{}
  $token = if ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } else { $env:GH_TOKEN }
  if ($token) {
    $headers['Authorization'] = "Bearer $token"
  }
  return $headers
}

function Get-OpenHumanWindowsAssetFromManifest {
  <#
  .SYNOPSIS
    The Windows x64 MSI of the release a latest.json updater manifest names.
  .DESCRIPTION
    Every release ships latest.json, served from the release download path with
    no API quota. It names the version; the MSI's name follows the release
    workflow's pattern. Returns $null when the manifest has no usable version.
  #>
  param(
    [Parameter(Mandatory = $true)]
    [object]$Manifest,
    [Parameter(Mandatory = $true)]
    [string]$Repo
  )
  $version = ("$($Manifest.version)" -replace '^v', '')
  if ($version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$') {
    return $null
  }
  $name = "OpenHuman_${version}_x64_en-US.msi"
  return [pscustomobject]@{
    tag                  = $version
    name                 = $name
    browser_download_url = "https://github.com/$Repo/releases/download/v$version/$name"
  }
}

# Wrap in a function so `param()` works when piped via `irm | iex`.
# When piped, PowerShell cannot bind param() at the top-level scope.
function Install-OpenHuman {
  param(
    [switch]$Help,
    [switch]$Version,
    [string]$Channel = "stable",
    [switch]$DryRun
  )

  $ErrorActionPreference = "Stop"

  $InstallerVersion = "1.1.0"
  $Repo = "tinyhumansai/openhuman"
  $LatestReleaseApiUrl = "https://api.github.com/repos/$Repo/releases/latest"
  $LatestManifestUrl = "https://github.com/$Repo/releases/latest/download/latest.json"

  function Write-Info([string]$Message) { Write-Host "-> $Message" -ForegroundColor Cyan }
  function Write-Ok([string]$Message) { Write-Host "OK $Message" -ForegroundColor Green }
  function Write-WarnMsg([string]$Message) { Write-Host "!  $Message" -ForegroundColor Yellow }

  function Show-Usage {
    @"
OpenHuman Installer (Windows)

Usage:
  install.ps1 [-Channel stable] [-DryRun] [-Help] [-Version]

Examples:
  irm https://raw.githubusercontent.com/tinyhumansai/openhuman/main/scripts/install.ps1 | iex
  .\scripts\install.ps1 -DryRun
"@
  }

  if ($Help) {
    Show-Usage
    return
  }

  if ($Version) {
    Write-Output "openhuman-installer $InstallerVersion"
    return
  }

  if ($Channel -ne "stable") {
    throw "Only -Channel stable is currently supported."
  }

  if ($env:OS -ne "Windows_NT") {
    throw "This installer is for Windows only."
  }

  $arch = Get-OpenHumanWindowsArchitecture

  if ($arch -notin @("x64", "amd64")) {
    throw "Unsupported architecture: $arch (Windows x64 required)."
  }

  Write-Ok "Detected platform: windows/x64"

  $release = $null
  $releaseTag = ""
  $assetName = ""
  $assetUrl = ""
  $assetDigest = ""

  try {
    $release = Invoke-RestMethod -Uri $LatestReleaseApiUrl -Headers (Get-OpenHumanGitHubApiHeaders) -UseBasicParsing
    $releaseTag = ($release.tag_name -replace '^v', '')
    $selected = Select-OpenHumanWindowsAssetFromRelease -Release $release
    if ($selected) {
      $assetName = $selected.name
      $assetUrl = $selected.browser_download_url
      if ($selected.digest) {
        $assetDigest = ($selected.digest -replace '^sha256:', '')
      }
    }
  } catch {
    # The unauthenticated API allows 60 requests an hour per IP, and shared
    # addresses (campus networks, CGNAT, VPNs) run out of it often. Resolve the
    # release from its latest.json instead. If that fails too, the API's own
    # error is the one reported.
    $apiError = $_
    Write-WarnMsg "GitHub API lookup failed: $($apiError.Exception.Message)"
    Write-Info "Falling back to the release manifest (latest.json). Set GITHUB_TOKEN to use the API with a higher limit."
    try {
      $manifest = Invoke-RestMethod -Uri $LatestManifestUrl -UseBasicParsing
      $selected = Get-OpenHumanWindowsAssetFromManifest -Manifest $manifest -Repo $Repo
    } catch {
      $selected = $null
    }
    if (-not $selected) {
      throw $apiError
    }
    $releaseTag = $selected.tag
    $assetName = $selected.name
    $assetUrl = $selected.browser_download_url
  }

  if (-not $assetUrl) {
    throw "No Windows x64 installer artifact found in latest release. Ensure release workflow publishes Windows MSI/EXE assets."
  }

  Write-Ok "Resolved latest release ($releaseTag): $assetName"

  $tmpFile = Join-Path $env:TEMP $assetName
  if ($DryRun) {
    Write-Output "DRY RUN: download $assetUrl -> $tmpFile"
  } else {
    Write-Info "Downloading $assetName"
    Invoke-WebRequest -Uri $assetUrl -OutFile $tmpFile -UseBasicParsing
  }

  if ($assetDigest) {
    if ($DryRun) {
      Write-Output "DRY RUN: verify SHA256 $assetDigest"
    } else {
      $fileHash = (Get-FileHash -Path $tmpFile -Algorithm SHA256).Hash.ToLowerInvariant()
      if ($fileHash -ne $assetDigest.ToLowerInvariant()) {
        throw "SHA256 mismatch for $assetName. Expected: $assetDigest. Actual: $fileHash."
      }
      Write-Ok "Integrity verified (sha256)"
    }
  } else {
    Write-WarnMsg "No SHA256 digest available for $assetName; skipping integrity verification."
  }

  if ($DryRun) {
    if ($assetName -like "*.msi") {
      $dryMsiArgs = Get-OpenHumanMsiexecInstallArgumentList -MsiPath $tmpFile
      Write-Output "DRY RUN: msiexec ArgumentList = $($dryMsiArgs | ConvertTo-Json -Compress)"
      if (Test-OpenHumanWindowsProcessElevated) {
        Write-Output "DRY RUN: (already elevated) Start-Process msiexec -Wait -ArgumentList <above>"
      } else {
        Write-Output "DRY RUN: (non-admin) Start-Process msiexec -Verb RunAs -Wait -ArgumentList <above>"
      }
    } else {
      Write-Output "DRY RUN: Start-Process `"$tmpFile`" -Wait"
    }
    return
  }

  Write-Info "Installing OpenHuman"
  if ($assetName -like "*.msi") {
    $msiArgs = Get-OpenHumanMsiexecInstallArgumentList -MsiPath $tmpFile
    $elevated = Test-OpenHumanWindowsProcessElevated
    if ($elevated) {
      $proc = Start-Process -FilePath "msiexec.exe" -ArgumentList $msiArgs -Wait -PassThru
    } else {
      Write-Info "Requesting administrator approval for machine-wide install (UAC)…"
      $proc = Start-Process -FilePath "msiexec.exe" -ArgumentList $msiArgs -Verb RunAs -Wait -PassThru
    }
    if (-not (Test-OpenHumanInstallerExitCodeSucceeded -ExitCode $proc.ExitCode -InstallerType "MSI")) {
      Write-WarnMsg "If this persists, capture a log: msiexec /i `"$tmpFile`" /l*v `"$env:TEMP\OpenHuman-msi.log`""
    }
    Assert-OpenHumanInstallerProcessSucceeded -ExitCode $proc.ExitCode -InstallerType "MSI"
  } elseif ($assetName -like "*.exe") {
    $proc = Start-Process -FilePath $tmpFile -Wait -PassThru
    Assert-OpenHumanInstallerProcessSucceeded -ExitCode $proc.ExitCode -InstallerType "EXE"
  } else {
    throw "Unsupported Windows installer type: $assetName"
  }
  # Installed: the ~100 MB download is not needed in %TEMP% any more. A failed
  # install keeps it, for the msiexec log command above. msiexec can hold the
  # file for a moment after it exits, so retry briefly, then say where it stays.
  $removed = $false
  for ($try = 1; $try -le 3 -and -not $removed; $try++) {
    try {
      Remove-Item -LiteralPath $tmpFile -Force -ErrorAction Stop
      $removed = $true
    } catch {
      if ($try -lt 3) { Start-Sleep -Seconds 1 }
      else { Write-WarnMsg "[install] cleanup: could not remove the installer download, it stays at $tmpFile ($($_.Exception.Message))" }
    }
  }

  $expectedPaths = Get-OpenHumanInstalledExecutableCandidates -AssetName $assetName
  $launchPath = $expectedPaths | Where-Object { Test-Path $_ } | Select-Object -First 1

  Write-Output ""
  Write-Output "OpenHuman is ready."
  if ($launchPath) {
    Write-Output "Launch: `"$launchPath`""
    try {
      $pathUpdate = Add-OpenHumanDirectoryToUserPath -Directory (Split-Path -Parent $launchPath)
      if ($pathUpdate.Added) {
        Write-Ok 'Added OpenHuman to your user PATH.'
      } else {
        Write-Ok 'OpenHuman is already in your user PATH.'
      }
      if (-not $pathUpdate.Notified) {
        Write-WarnMsg 'The PATH change was saved, but Windows did not notify other applications.'
        if ($pathUpdate.NotificationError) {
          Write-Info "Environment notification failed: $($pathUpdate.NotificationError)"
        }
        Write-Info 'If a new terminal does not find OpenHuman, sign out and back in.'
      } else {
        Write-Info 'Open a new terminal before running OpenHuman.'
      }
    } catch {
      Write-WarnMsg "Could not add OpenHuman to your user PATH: $($_.Exception.Message)"
      Write-Info "To launch it directly: `"$launchPath`""
    }
    Write-Output "Uninstall: Settings -> Apps -> Installed apps -> OpenHuman"
  } else {
    Write-WarnMsg "Could not locate installed executable automatically."
    Write-Output "Try launching OpenHuman from Start Menu."
    Write-Output "Uninstall: Settings -> Apps -> Installed apps -> OpenHuman"
  }
}

# Run when executed as a script; skip when dot-sourced (e.g. unit tests).
if ($MyInvocation.InvocationName -ne '.') {
  Install-OpenHuman @args
}
