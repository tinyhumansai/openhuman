#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Unit tests for scripts/install.ps1 helpers (#913 MSI argument contract).

.DESCRIPTION
  Dot-sources install.ps1 (does not run Install-OpenHuman) and validates
  Get-OpenHumanMsiexecInstallArgumentList, Select-OpenHumanWindowsAssetFromRelease,
  Test-OpenHumanWindowsProcessElevated, and installer failure propagation.

  Run from repo root:
    pwsh -NoProfile -File scripts/tests/OpenHumanWindowsInstall.Tests.ps1
#>
$ErrorActionPreference = 'Stop'

$installScript = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') 'install.ps1')).Path
. $installScript

$testCount = 0
$failCount = 0

function Assert-Equal {
  param(
    [string]$Expected,
    [string]$Actual,
    [string]$Message
  )
  $script:testCount++
  if ($Expected -ne $Actual) {
    $script:failCount++
    Write-Host "FAIL: $Message" -ForegroundColor Red
    Write-Host "  expected: $Expected" -ForegroundColor Red
    Write-Host "  actual:   $Actual" -ForegroundColor Red
  } else {
    Write-Host "ok $Message" -ForegroundColor Green
  }
}

function Assert-True {
  param([bool]$Condition, [string]$Message)
  $script:testCount++
  if (-not $Condition) {
    $script:failCount++
    Write-Host "FAIL: $Message" -ForegroundColor Red
  } else {
    Write-Host "ok $Message" -ForegroundColor Green
  }
}

function Assert-DoesNotThrow {
  param([scriptblock]$Action, [string]$Message)
  $script:testCount++
  try {
    & $Action | Out-Null
    Write-Host "ok $Message" -ForegroundColor Green
  } catch {
    $script:failCount++
    Write-Host "FAIL: $Message" -ForegroundColor Red
    Write-Host "  unexpected error: $($_.Exception.Message)" -ForegroundColor Red
  }
}

function Assert-Throws {
  param([scriptblock]$Action, [string]$ExpectedMessage, [string]$Message)
  $script:testCount++
  try {
    & $Action | Out-Null
    $script:failCount++
    Write-Host "FAIL: $Message" -ForegroundColor Red
    Write-Host "  expected error: $ExpectedMessage" -ForegroundColor Red
    Write-Host "  actual: no terminating error" -ForegroundColor Red
  } catch {
    $actualMessage = $_.Exception.Message
    if ($ExpectedMessage -ne $actualMessage) {
      $script:failCount++
      Write-Host "FAIL: $Message" -ForegroundColor Red
      Write-Host "  expected error: $ExpectedMessage" -ForegroundColor Red
      Write-Host "  actual error:   $actualMessage" -ForegroundColor Red
    } else {
      Write-Host "ok $Message" -ForegroundColor Green
    }
  }
}

Write-Host "`n== Get-OpenHumanMsiexecInstallArgumentList (#913) ==" -ForegroundColor Cyan
$p = 'C:\Temp\OpenHuman_0.0.0_x64_en-US.msi'
$args = Get-OpenHumanMsiexecInstallArgumentList -MsiPath $p
Assert-True ($args.Count -eq 4) 'returns exactly 4 argument tokens'
Assert-Equal '/i' $args[0] 'first token is /i'
Assert-Equal ('"{0}"' -f $p) $args[1] 'second token is quoted MSI path'
$pSpaces = 'C:\Temp\Test User\OpenHuman_0.0.0_x64_en-US.msi'
$argsSpaces = Get-OpenHumanMsiexecInstallArgumentList -MsiPath $pSpaces
Assert-Equal ('"{0}"' -f $pSpaces) $argsSpaces[1] 'path with spaces remains quoted for Start-Process'
Assert-Equal '/qn' $args[2] 'third token is /qn'
Assert-Equal '/norestart' $args[3] 'fourth token is /norestart'
Assert-True ($args -notcontains 'MSIINSTALLPERUSER') 'must not set MSIINSTALLPERUSER (perMachine MSI)'
Assert-True ($args -notcontains 'ALLUSERS=2') 'must not set ALLUSERS=2'
Assert-True ($args -notcontains 'ALLUSERS=1') 'must not set ALLUSERS=1 (use package default)'
$joined = $args -join ' '
Assert-True ($joined -notmatch 'MSIINSTALLPERUSER') 'joined args omit MSIINSTALLPERUSER'
Assert-True ($joined -notmatch 'ALLUSERS') 'joined args omit ALLUSERS'

Write-Host "`n== Add-OpenHumanDirectoryToPathValue (#8497) ==" -ForegroundColor Cyan
$openHumanDirectory = 'C:\Program Files\OpenHuman'
$emptyPath = Add-OpenHumanDirectoryToPathValue -PathValue '' -Directory $openHumanDirectory
Assert-Equal $openHumanDirectory $emptyPath 'adds the install directory to an empty PATH'
$existingPath = 'C:\Windows;C:\Tools'
$updatedPath = Add-OpenHumanDirectoryToPathValue -PathValue $existingPath -Directory $openHumanDirectory
Assert-Equal "$existingPath;$openHumanDirectory" $updatedPath 'preserves existing PATH entries'
$existingOpenHumanDirectory = 'C:\Tools;C:\Program Files\OpenHuman\'
$existingPath = Add-OpenHumanDirectoryToPathValue -PathValue $existingOpenHumanDirectory -Directory 'c:\program files\openhuman'
Assert-Equal $existingOpenHumanDirectory $existingPath 'avoids a case-insensitive duplicate with a trailing separator'
$environmentPathEntry = '%ProgramFiles%\OpenHuman'
$originalProgramFiles = $env:ProgramFiles
try {
  $env:ProgramFiles = 'C:\Program Files'
  $existingPath = Add-OpenHumanDirectoryToPathValue -PathValue $environmentPathEntry -Directory "$env:ProgramFiles\OpenHuman" -ExpandEntries
  Assert-Equal $environmentPathEntry $existingPath 'recognizes an existing environment-variable path entry'
  $existingPath = Add-OpenHumanDirectoryToPathValue -PathValue $environmentPathEntry -Directory "$env:ProgramFiles\OpenHuman"
  Assert-Equal "$environmentPathEntry;$env:ProgramFiles\OpenHuman" $existingPath 'keeps REG_SZ-style PATH entries literal'
} finally {
  $env:ProgramFiles = $originalProgramFiles
}

Write-Host "`n== Select-OpenHumanWindowsAssetFromRelease ==" -ForegroundColor Cyan
$release = [pscustomobject]@{
  assets = @(
    [pscustomobject]@{ name = 'OpenHuman_1.0.0_x64_en-US.msi'; browser_download_url = 'https://example/msi' }
    [pscustomobject]@{ name = 'other.zip'; browser_download_url = 'https://example/z' }
  )
}
$sel = Select-OpenHumanWindowsAssetFromRelease -Release $release
Assert-Equal 'OpenHuman_1.0.0_x64_en-US.msi' $sel.name 'prefers MSI over other assets'

$releaseExe = [pscustomobject]@{
  assets = @(
    [pscustomobject]@{ name = 'OpenHuman_1.0.0_x64-setup.exe'; browser_download_url = 'https://example/exe' }
  )
}
$sel2 = Select-OpenHumanWindowsAssetFromRelease -Release $releaseExe
Assert-True ($null -ne $sel2) 'selects exe when no msi'
Assert-Equal 'OpenHuman_1.0.0_x64-setup.exe' $sel2.name 'exe name matches pattern'

$releaseEmpty = [pscustomobject]@{ assets = @() }
$sel3 = Select-OpenHumanWindowsAssetFromRelease -Release $releaseEmpty
Assert-True ($null -eq $sel3) 'null when no assets'

Write-Host "`n== Test-OpenHumanWindowsProcessElevated ==" -ForegroundColor Cyan
$t = Test-OpenHumanWindowsProcessElevated
Assert-True ($t -is [bool]) 'returns a boolean'

Write-Host "`n== Installer failure propagation ==" -ForegroundColor Cyan
Assert-DoesNotThrow { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 0 -InstallerType 'MSI' } 'accepts a successful child process'
Assert-DoesNotThrow { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 1641 -InstallerType 'MSI' } 'accepts an MSI success that initiated a reboot'
Assert-DoesNotThrow { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 3010 -InstallerType 'MSI' } 'accepts an MSI success that requires a reboot'
Assert-Throws { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 1603 -InstallerType 'MSI' } 'MSI install failed with exit code 1603.' 'turns an MSI failure into a terminating error'
Assert-Throws { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 5 -InstallerType 'EXE' } 'Installer exited with code 5.' 'turns an EXE failure into a terminating error'
Assert-Throws { Assert-OpenHumanInstallerProcessSucceeded -ExitCode 3010 -InstallerType 'EXE' } 'Installer exited with code 3010.' 'does not treat MSI reboot codes as EXE success'

$versionOutput = (Install-OpenHuman -Version | Out-String).Trim()
Assert-Equal 'openhuman-installer 1.1.0' $versionOutput '-Version remains successful'
Assert-Throws { Install-OpenHuman -Channel 'preview' } 'Only -Channel stable is currently supported.' 'invalid arguments terminate instead of returning success'

$originalArch = $env:PROCESSOR_ARCHITECTURE
$originalOs = $env:OS
try {
  $env:OS = 'Windows_NT'
  $env:PROCESSOR_ARCHITECTURE = 'AMD64'
  function Invoke-RestMethod { throw 'release API unavailable' }
  Assert-Throws { Install-OpenHuman -DryRun } 'release API unavailable' 'release API failures preserve their error record'
} finally {
  Remove-Item Function:\Invoke-RestMethod -ErrorAction SilentlyContinue
  $env:PROCESSOR_ARCHITECTURE = $originalArch
  $env:OS = $originalOs
}

Write-Host "`n== Get-OpenHumanWindowsArchitecture (#8819) ==" -ForegroundColor Cyan
$originalArch = $env:PROCESSOR_ARCHITECTURE
$originalWow = $env:PROCESSOR_ARCHITEW6432
try {
  $env:PROCESSOR_ARCHITEW6432 = $null
  $env:PROCESSOR_ARCHITECTURE = 'AMD64'
  Assert-Equal 'amd64' (Get-OpenHumanWindowsArchitecture) '64-bit PowerShell reports the machine architecture'
  $env:PROCESSOR_ARCHITECTURE = 'x86'
  $env:PROCESSOR_ARCHITEW6432 = 'AMD64'
  Assert-Equal 'amd64' (Get-OpenHumanWindowsArchitecture) '32-bit PowerShell on 64-bit Windows reads PROCESSOR_ARCHITEW6432'
  $env:PROCESSOR_ARCHITEW6432 = $null
  Assert-Equal 'x86' (Get-OpenHumanWindowsArchitecture) 'real 32-bit Windows stays x86'
} finally {
  $env:PROCESSOR_ARCHITECTURE = $originalArch
  $env:PROCESSOR_ARCHITEW6432 = $originalWow
}

Write-Host "`n== Get-OpenHumanWindowsAssetFromManifest (#8819) ==" -ForegroundColor Cyan
$fromManifest = Get-OpenHumanWindowsAssetFromManifest -Manifest ([pscustomobject]@{ version = '0.64.15' }) -Repo 'tinyhumansai/openhuman'
Assert-Equal 'OpenHuman_0.64.15_x64_en-US.msi' $fromManifest.name 'names the x64 MSI of the manifest version'
Assert-Equal 'https://github.com/tinyhumansai/openhuman/releases/download/v0.64.15/OpenHuman_0.64.15_x64_en-US.msi' $fromManifest.browser_download_url 'points at the release download path, not the API'
$fromTaggedManifest = Get-OpenHumanWindowsAssetFromManifest -Manifest ([pscustomobject]@{ version = 'v1.2.3' }) -Repo 'tinyhumansai/openhuman'
Assert-Equal '1.2.3' $fromTaggedManifest.tag 'strips a leading v from the manifest version'
$fromBadManifest = Get-OpenHumanWindowsAssetFromManifest -Manifest ([pscustomobject]@{ version = '<html>' }) -Repo 'tinyhumansai/openhuman'
Assert-True ($null -eq $fromBadManifest) 'null when the manifest has no usable version'

Write-Host "`n== Get-OpenHumanInstalledExecutableCandidates (#8819) ==" -ForegroundColor Cyan
$originalProgramFiles = $env:ProgramFiles
$originalProgramW6432 = $env:ProgramW6432
$originalLocalAppData = $env:LOCALAPPDATA
try {
  $env:LOCALAPPDATA = 'C:\Users\t\AppData\Local'
  # 32-bit PowerShell on 64-bit Windows: ProgramFiles is the x86 folder.
  $env:ProgramFiles = 'C:\Program Files (x86)'
  $env:ProgramW6432 = 'C:\Program Files'
  $candidates = @(Get-OpenHumanInstalledExecutableCandidates -AssetName 'OpenHuman_0.64.15_x64_en-US.msi')
  Assert-Equal 'C:\Program Files\OpenHuman\OpenHuman.exe' $candidates[0] 'a WoW64 host looks for the x64 MSI in the native Program Files'
  Assert-Equal 'C:\Users\t\AppData\Local\Programs\OpenHuman\OpenHuman.exe' $candidates[1] 'then the per-user folder'
  $exeCandidates = @(Get-OpenHumanInstalledExecutableCandidates -AssetName 'OpenHuman_0.64.15_x64-setup.exe')
  Assert-Equal 'C:\Users\t\AppData\Local\Programs\OpenHuman\OpenHuman.exe' $exeCandidates[0] 'the setup exe looks per-user first'
  # 32-bit Windows has no ProgramW6432.
  $env:ProgramW6432 = $null
  $env:ProgramFiles = 'C:\Program Files'
  Assert-Equal 'C:\Program Files\OpenHuman\OpenHuman.exe' (@(Get-OpenHumanInstalledExecutableCandidates -AssetName 'x.msi'))[0] 'falls back to ProgramFiles without ProgramW6432'
} finally {
  $env:ProgramFiles = $originalProgramFiles
  $env:ProgramW6432 = $originalProgramW6432
  $env:LOCALAPPDATA = $originalLocalAppData
}

Write-Host "`n== Get-OpenHumanGitHubApiHeaders (#8819) ==" -ForegroundColor Cyan
$originalToken = $env:GITHUB_TOKEN
$originalGhToken = $env:GH_TOKEN
try {
  $env:GITHUB_TOKEN = $null
  $env:GH_TOKEN = $null
  Assert-True (-not (Get-OpenHumanGitHubApiHeaders).ContainsKey('Authorization')) 'no Authorization header without a token'
  Assert-True (-not (Get-OpenHumanGitHubApiHeaders).ContainsKey('User-Agent')) 'no User-Agent header (Windows PowerShell 5.1 refuses it in -Headers)'
  $env:GH_TOKEN = 'gh-test'
  Assert-Equal 'Bearer gh-test' (Get-OpenHumanGitHubApiHeaders)['Authorization'] 'uses GH_TOKEN'
  $env:GITHUB_TOKEN = 'github-test'
  Assert-Equal 'Bearer github-test' (Get-OpenHumanGitHubApiHeaders)['Authorization'] 'GITHUB_TOKEN wins over GH_TOKEN'
} finally {
  $env:GITHUB_TOKEN = $originalToken
  $env:GH_TOKEN = $originalGhToken
}

Write-Host "`n== Release lookup falls back to latest.json (#8819) ==" -ForegroundColor Cyan
$originalArch = $env:PROCESSOR_ARCHITECTURE
$originalWow = $env:PROCESSOR_ARCHITEW6432
$originalOs = $env:OS
$originalTemp = $env:TEMP
$originalElevated = ${function:Test-OpenHumanWindowsProcessElevated}
try {
  $env:OS = 'Windows_NT'
  # The dry run names its download under TEMP, which Linux runners do not set.
  $env:TEMP = [IO.Path]::GetTempPath()
  $env:PROCESSOR_ARCHITECTURE = 'x86'
  $env:PROCESSOR_ARCHITEW6432 = 'AMD64'
  # The dry run asks for elevation; the CI runner is not Windows.
  ${function:Test-OpenHumanWindowsProcessElevated} = { $false }
  function Invoke-RestMethod {
    param([string]$Uri, [hashtable]$Headers, [switch]$UseBasicParsing)
    if ($Uri -like 'https://api.github.com/*') {
      throw 'Response status code does not indicate success: 403 (rate limit exceeded).'
    }
    return [pscustomobject]@{ version = '0.64.15' }
  }
  $dryRun = (Install-OpenHuman -DryRun *>&1 | Out-String)
  Assert-True ($dryRun -match [regex]::Escape('DRY RUN: download https://github.com/tinyhumansai/openhuman/releases/download/v0.64.15/OpenHuman_0.64.15_x64_en-US.msi')) 'a rate-limited API falls back to the MSI named by latest.json, from 32-bit PowerShell'
  Assert-True ($dryRun -match 'skipping integrity verification') 'says the fallback cannot verify a SHA256 digest'
} finally {
  Remove-Item Function:\Invoke-RestMethod -ErrorAction SilentlyContinue
  ${function:Test-OpenHumanWindowsProcessElevated} = $originalElevated
  $env:TEMP = $originalTemp
  $env:PROCESSOR_ARCHITECTURE = $originalArch
  $env:PROCESSOR_ARCHITEW6432 = $originalWow
  $env:OS = $originalOs
}

$originalOs = $env:OS
try {
  $env:OS = 'OpenHumanTestUnsupported'
  Assert-Throws { Get-Content -Raw $installScript | Invoke-Expression } 'This installer is for Windows only.' 'piped irm|iex-style execution preserves terminating errors'
} finally {
  $env:OS = $originalOs
}

Write-Host "`n== $($testCount) checks, $failCount failed ==" -ForegroundColor $(if ($failCount -eq 0) { 'Green' } else { 'Red' })
if ($failCount -gt 0) {
  exit 1
}
exit 0
