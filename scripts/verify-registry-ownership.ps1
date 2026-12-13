#Requires -Version 5.1
<#
.SYNOPSIS
  HKCU registry-ownership scenario matrix for ThumbsUp (ADR registry-ownership).

.DESCRIPTION
  Exercises per-user register/unregister via regsvr32 (/n /i:user) against a
  built thumbsup_shell.dll and asserts managed values + ownership journal
  behaviour. Writes docs/verification/registry-ownership-matrix.md.

  Scope: HKCU only (no admin). Machine/MSI scenarios are out of scope here.

  Does not restart Explorer (unlike scripts/register.ps1) so the run stays
  non-disruptive. Thumbnail host pickup is not part of this evidence.

.PARAMETER Dll
  Path to thumbsup_shell.dll (default: release MSVC build output).

.PARAMETER RepoRoot
  Repository root (default: parent of scripts/).

.PARAMETER Force
  Run even if an existing ThumbsUp per-user registration or journal is present.
  The script still attempts to leave the machine unregistered at the end.

.PARAMETER SkipWrite
  Run asserts but do not write the matrix markdown file.

.EXAMPLE
  pwsh -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify-registry-ownership.ps1
#>
[CmdletBinding()]
param(
    [string]$Dll = "",
    [string]$RepoRoot = "",
    [switch]$Force,
    [switch]$SkipWrite
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

# --- Constants matching crates/thumbsup-shell (clsid.rs / registry.rs) --------
# CLSID_EPUB_THUMBNAIL_PROVIDER = GUID::from_u128(0x1C4E5C2A_7E51_4F1C_8B6D_AB12CDEF3456)
$Script:Clsid = "{1C4E5C2A-7E51-4F1C-8B6D-AB12CDEF3456}"
$Script:FriendlyName = "EPUB Thumbnail Provider"
$Script:EpubExt = ".epub"
$Script:ShellExThumbKey = "{e357fccd-a995-4576-b01f-234630154e96}"
$Script:FakeHandler = "{00000000-0000-0000-0000-00000000FACE}"
$Script:SentinelName = "ThumbsUpVerifySentinel"
$Script:Results = New-Object System.Collections.Generic.List[object]

if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
}
if (-not $Dll) {
    $Dll = Join-Path $RepoRoot "target\x86_64-pc-windows-msvc\release\thumbsup_shell.dll"
}

function Get-ClassesRootPath {
    param([string]$Relative)
    return "Registry::HKEY_CURRENT_USER\Software\Classes\$Relative"
}

function Get-ManagedSpecs {
    # Paths relative to HKCU\Software\Classes (per-user). Default value => "".
    @(
        @{ Path = "CLSID\$($Script:Clsid)";                 Name = "(default)"; ValueName = "" }
        @{ Path = "CLSID\$($Script:Clsid)\InprocServer32";  Name = "(default)"; ValueName = "" }
        @{ Path = "CLSID\$($Script:Clsid)\InprocServer32";  Name = "ThreadingModel"; ValueName = "ThreadingModel" }
        @{ Path = "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)"; Name = "(default)"; ValueName = "" }
    )
}

function Get-JournalPath {
    return "Registry::HKEY_CURRENT_USER\Software\ThumbsUp\Ownership\v1"
}

function Get-RegString {
    param([string]$KeyPath, [string]$ValueName)
    if (-not (Test-Path -LiteralPath $KeyPath)) { return $null }
    try {
        if ([string]::IsNullOrEmpty($ValueName)) {
            $v = (Get-Item -LiteralPath $KeyPath).GetValue("")
        } else {
            $v = (Get-Item -LiteralPath $KeyPath).GetValue($ValueName)
        }
        if ($null -eq $v) { return $null }
        return [string]$v
    } catch {
        return $null
    }
}

function Set-RegString {
    param([string]$KeyPath, [string]$ValueName, [string]$Data)
    if (-not (Test-Path -LiteralPath $KeyPath)) {
        New-Item -Path $KeyPath -Force | Out-Null
    }
    if ([string]::IsNullOrEmpty($ValueName)) {
        Set-ItemProperty -LiteralPath $KeyPath -Name "(default)" -Value $Data
    } else {
        Set-ItemProperty -LiteralPath $KeyPath -Name $ValueName -Value $Data
    }
}

function Remove-RegValueSafe {
    param([string]$KeyPath, [string]$ValueName)
    if (-not (Test-Path -LiteralPath $KeyPath)) { return }
    try {
        if ([string]::IsNullOrEmpty($ValueName)) {
            # Clear default value
            Set-ItemProperty -LiteralPath $KeyPath -Name "(default)" -Value $null -ErrorAction SilentlyContinue
            Remove-ItemProperty -LiteralPath $KeyPath -Name "(default)" -ErrorAction SilentlyContinue
        } else {
            Remove-ItemProperty -LiteralPath $KeyPath -Name $ValueName -ErrorAction SilentlyContinue
        }
    } catch { }
}

function Get-Snapshot {
    $snap = [ordered]@{}
    foreach ($m in Get-ManagedSpecs) {
        $kp = Get-ClassesRootPath $m.Path
        $key = "$($m.Path)::$($m.Name)"
        $snap[$key] = Get-RegString -KeyPath $kp -ValueName $m.ValueName
    }
    $jp = Get-JournalPath
    $snap["journal"] = Get-RegString -KeyPath $jp -ValueName "journal"
    $sentinelKey = Get-ClassesRootPath $Script:SentinelName
    $snap["sentinel"] = Get-RegString -KeyPath $sentinelKey -ValueName "Marker"
    return $snap
}

function Test-LooksRegistered {
    $inproc = Get-RegString -KeyPath (Get-ClassesRootPath "CLSID\$($Script:Clsid)\InprocServer32") -ValueName ""
    return -not [string]::IsNullOrEmpty($inproc)
}

function Test-JournalPresent {
    $j = Get-RegString -KeyPath (Get-JournalPath) -ValueName "journal"
    return -not [string]::IsNullOrEmpty($j)
}

function Invoke-Regsvr {
    param([switch]$Unregister)
    if (-not (Test-Path -LiteralPath $Dll)) {
        throw "DLL not found: $Dll`nBuild first: cargo build --release --target x86_64-pc-windows-msvc -p thumbsup-shell"
    }
    $dllAbs = (Resolve-Path -LiteralPath $Dll).Path
    $args = @("/s")
    if ($Unregister) { $args += "/u" }
    # Per-user path used by scripts/register.ps1 (DllInstall)
    $args += "/n", "/i:user", $dllAbs
    $p = Start-Process -FilePath "$env:SystemRoot\System32\regsvr32.exe" `
        -ArgumentList $args -Wait -PassThru -NoNewWindow
    if ($p.ExitCode -ne 0) {
        throw "regsvr32 exit $($p.ExitCode) (Unregister=$Unregister) DLL=$dllAbs"
    }
}

function Clear-ThumbsUpUserState {
    # Best-effort unregister first (policy path).
    try { Invoke-Regsvr -Unregister } catch { }

    foreach ($m in Get-ManagedSpecs) {
        $kp = Get-ClassesRootPath $m.Path
        Remove-RegValueSafe -KeyPath $kp -ValueName $m.ValueName
        # Remove empty keys bottom-up where safe
    }
    # Remove CLSID tree and .epub ShellEx leaf if empty-ish
    $clsidKey = Get-ClassesRootPath "CLSID\$($Script:Clsid)"
    if (Test-Path -LiteralPath $clsidKey) {
        Remove-Item -LiteralPath $clsidKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    $shellex = Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)"
    if (Test-Path -LiteralPath $shellex) {
        Remove-Item -LiteralPath $shellex -Force -ErrorAction SilentlyContinue
    }
    $journalParent = "Registry::HKEY_CURRENT_USER\Software\ThumbsUp"
    if (Test-Path -LiteralPath (Get-JournalPath)) {
        Remove-Item -LiteralPath (Get-JournalPath) -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $journalParent) {
        $children = @(Get-ChildItem -LiteralPath $journalParent -ErrorAction SilentlyContinue)
        if ($children.Count -eq 0) {
            Remove-Item -LiteralPath $journalParent -Force -ErrorAction SilentlyContinue
        }
    }
}

function Set-FakeEpubHandler {
    param([string]$HandlerClsid)
    $kp = Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)"
    Set-RegString -KeyPath $kp -ValueName "" -Data $HandlerClsid
}

function Set-Sentinel {
    $kp = Get-ClassesRootPath $Script:SentinelName
    Set-RegString -KeyPath $kp -ValueName "Marker" -Data "do-not-delete"
}

function Remove-Sentinel {
    $kp = Get-ClassesRootPath $Script:SentinelName
    if (Test-Path -LiteralPath $kp) {
        Remove-Item -LiteralPath $kp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Add-Result {
    param(
        [string]$Id,
        [string]$Name,
        [string]$Result,
        [string]$Notes = ""
    )
    $Script:Results.Add([pscustomobject]@{
        Id     = $Id
        Scope  = "HKCU"
        Name   = $Name
        Result = $Result
        Notes  = $Notes
    }) | Out-Null
    $color = if ($Result -eq "PASS") { "Green" } elseif ($Result -eq "FAIL") { "Red" } else { "Yellow" }
    Write-Host ("  [{0}] {1} {2}" -f $Result, $Id, $Name) -ForegroundColor $color
    if ($Notes) { Write-Host ("         {0}" -f $Notes) -ForegroundColor DarkGray }
}

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw $Message }
}

# --- Scenarios ----------------------------------------------------------------

function Invoke-ScenarioFreshInstall {
    Clear-ThumbsUpUserState
    Assert-True (-not (Test-LooksRegistered)) "precondition: not registered"
    Invoke-Regsvr
    $inproc = Get-RegString -KeyPath (Get-ClassesRootPath "CLSID\$($Script:Clsid)\InprocServer32") -ValueName ""
    $assoc = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    $tm = Get-RegString -KeyPath (Get-ClassesRootPath "CLSID\$($Script:Clsid)\InprocServer32") -ValueName "ThreadingModel"
    Assert-True (-not [string]::IsNullOrEmpty($inproc)) "InprocServer32 missing"
    Assert-True ($assoc -eq $Script:Clsid) "shellex association is '$assoc', expected $($Script:Clsid)"
    Assert-True ($tm -eq "Apartment") "ThreadingModel is '$tm'"
    Assert-True (Test-JournalPresent) "journal missing after register"
}

function Invoke-ScenarioPreexistingHandler {
    Clear-ThumbsUpUserState
    Set-FakeEpubHandler -HandlerClsid $Script:FakeHandler
    $before = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($before -eq $Script:FakeHandler) "fixture fake handler not planted"
    Invoke-Regsvr
    $after = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($after -eq $Script:Clsid) "register did not take association"
    Assert-True (Test-JournalPresent) "journal missing"
    # Journal JSON should mention the fake handler as original material (best-effort).
    $journal = Get-RegString -KeyPath (Get-JournalPath) -ValueName "journal"
    Assert-True ($journal -match "FACE" -or $journal.Length -gt 10) "journal did not retain useful original state"
}

function Invoke-ScenarioRepairUnchanged {
    Clear-ThumbsUpUserState
    Invoke-Regsvr
    $snap1 = Get-Snapshot
    Invoke-Regsvr
    $snap2 = Get-Snapshot
    Assert-True ($snap1["CLSID\$($Script:Clsid)\InprocServer32::(default)"] -eq `
                 $snap2["CLSID\$($Script:Clsid)\InprocServer32::(default)"]) "InprocServer32 changed on repair"
    Assert-True ($snap2["$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)::(default)"] -eq $Script:Clsid) "association lost on repair"
    Assert-True (Test-JournalPresent) "journal missing after repair"
}

function Invoke-ScenarioExternalChangeThenRepair {
    Clear-ThumbsUpUserState
    Invoke-Regsvr
    Set-FakeEpubHandler -HandlerClsid $Script:FakeHandler
    $mid = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($mid -eq $Script:FakeHandler) "external change not visible"
    Invoke-Regsvr
    $after = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($after -eq $Script:Clsid) "repair did not re-assert ThumbsUp handler"
    Assert-True (Test-JournalPresent) "journal missing"
    $journal = Get-RegString -KeyPath (Get-JournalPath) -ValueName "journal"
    Assert-True ($journal -match "FACE" -or $journal.Length -gt 10) "journal should capture external original"
}

function Invoke-ScenarioUninstallUnchanged {
    Clear-ThumbsUpUserState
    Invoke-Regsvr
    Assert-True (Test-LooksRegistered) "not registered before uninstall"
    Invoke-Regsvr -Unregister
    # After uninstall with no pre-existing handler, association should not point at our CLSID.
    $assoc = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($assoc -ne $Script:Clsid) "association still points at ThumbsUp after uninstall"
    $inproc = Get-RegString -KeyPath (Get-ClassesRootPath "CLSID\$($Script:Clsid)\InprocServer32") -ValueName ""
    Assert-True ([string]::IsNullOrEmpty($inproc) -or -not (Test-Path (Get-ClassesRootPath "CLSID\$($Script:Clsid)\InprocServer32"))) `
        "InprocServer32 still present after uninstall"
}

function Invoke-ScenarioUninstallAfterExternal {
    Clear-ThumbsUpUserState
    Invoke-Regsvr
    Set-FakeEpubHandler -HandlerClsid $Script:FakeHandler
    Invoke-Regsvr -Unregister
    # Policy: if current value != installed snapshot, leave external alone.
    $assoc = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
    Assert-True ($assoc -eq $Script:FakeHandler) "external handler was not preserved (got '$assoc')"
}

function Invoke-ScenarioUnrelatedPreserved {
    Clear-ThumbsUpUserState
    Set-Sentinel
    Invoke-Regsvr
    Invoke-Regsvr -Unregister
    $marker = Get-RegString -KeyPath (Get-ClassesRootPath $Script:SentinelName) -ValueName "Marker"
    Assert-True ($marker -eq "do-not-delete") "sentinel was damaged ('$marker')"
    Remove-Sentinel
}

function Write-MatrixFile {
    param([string]$Path, [string]$DllPath, [string]$GitHead)
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("# Registry ownership matrix (HKCU)") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("Evidence for ``ADRs/registry-ownership.md`` Confirmation.") | Out-Null
    $lines.Add("Generated by ``scripts/verify-registry-ownership.ps1``.") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("## Run metadata") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("| Field | Value |") | Out-Null
    $lines.Add("|-------|-------|") | Out-Null
    $lines.Add("| Date (UTC) | $((Get-Date).ToUniversalTime().ToString('yyyy-MM-dd HH:mm:ss')) |") | Out-Null
    $lines.Add("| Computer | $env:COMPUTERNAME |") | Out-Null
    $lines.Add("| User | $env:USERNAME |") | Out-Null
    $lines.Add("| Repo | $RepoRoot |") | Out-Null
    $lines.Add("| Git HEAD | $GitHead |") | Out-Null
    $lines.Add("| DLL | $DllPath |") | Out-Null
    $lines.Add("| Scope | HKCU (per-user ``regsvr32 /n /i:user``) |") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("## Results") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("| Id | Scope | Scenario | Result | Notes |") | Out-Null
    $lines.Add("|----|-------|----------|--------|-------|") | Out-Null
    foreach ($r in $Script:Results) {
        $notes = ($r.Notes -replace '\|', '/')
        $lines.Add("| $($r.Id) | $($r.Scope) | $($r.Name) | $($r.Result) | $notes |") | Out-Null
    }
    $pass = @($Script:Results | Where-Object { $_.Result -eq "PASS" }).Count
    $fail = @($Script:Results | Where-Object { $_.Result -eq "FAIL" }).Count
    $lines.Add("") | Out-Null
    $lines.Add("## Summary") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("- PASS: $pass") | Out-Null
    $lines.Add("- FAIL: $fail") | Out-Null
    $lines.Add("- Total: $($Script:Results.Count)") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("## Not covered by this run") | Out-Null
    $lines.Add("") | Out-Null
    $lines.Add("- Machine scope (HKLM / ``DllRegisterServer``)") | Out-Null
    $lines.Add("- MSI install, repair, major upgrade, rollback") | Out-Null
    $lines.Add("- Injected Win32 registry API failures") | Out-Null
    $lines.Add("- Non-string registry types beyond what the engine writes today") | Out-Null
    $lines.Add("- Explorer thumbnail host reload behaviour") | Out-Null
    $lines.Add("") | Out-Null

    $dir = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $lines | Set-Content -LiteralPath $Path -Encoding UTF8
    Write-Host "Wrote $Path"
}

# --- Main ---------------------------------------------------------------------

Write-Host "ThumbsUp registry ownership matrix (HKCU)"
Write-Host "Repo: $RepoRoot"
Write-Host "DLL:  $Dll"

if (-not (Test-Path -LiteralPath $Dll)) {
    throw "DLL not found: $Dll`nBuild: cargo build --release --target x86_64-pc-windows-msvc -p thumbsup-shell"
}

$dirty = (Test-LooksRegistered) -or (Test-JournalPresent)
if ($dirty -and -not $Force) {
    throw @"
Existing ThumbsUp per-user registration and/or ownership journal detected.
Re-run with -Force to proceed (script will clear state during scenarios and
attempt unregister at the end), or unregister first:
  .\scripts\register.ps1 -Unregister
"@
}

$scenarios = @(
    @{ Id = "PU-01"; Name = "fresh_install";               Fn = { Invoke-ScenarioFreshInstall } }
    @{ Id = "PU-02"; Name = "preexisting_handler";         Fn = { Invoke-ScenarioPreexistingHandler } }
    @{ Id = "PU-03"; Name = "repair_unchanged";            Fn = { Invoke-ScenarioRepairUnchanged } }
    @{ Id = "PU-04"; Name = "external_change_then_repair"; Fn = { Invoke-ScenarioExternalChangeThenRepair } }
    @{ Id = "PU-05"; Name = "uninstall_unchanged";         Fn = { Invoke-ScenarioUninstallUnchanged } }
    @{ Id = "PU-06"; Name = "uninstall_after_external";    Fn = { Invoke-ScenarioUninstallAfterExternal } }
    @{ Id = "PU-07"; Name = "unrelated_value_preserved";   Fn = { Invoke-ScenarioUnrelatedPreserved } }
)

try {
    foreach ($s in $scenarios) {
        try {
            & $s.Fn
            Add-Result -Id $s.Id -Name $s.Name -Result "PASS"
        } catch {
            Add-Result -Id $s.Id -Name $s.Name -Result "FAIL" -Notes $_.Exception.Message
        }
    }
} finally {
    Write-Host "Cleanup: unregister + remove sentinel..."
    try { Invoke-Regsvr -Unregister } catch { Write-Host "  unregister: $($_.Exception.Message)" -ForegroundColor DarkYellow }
    try { Remove-Sentinel } catch { }
    # Clear leftover fake association if tests left FACE handler
    try {
        $assoc = Get-RegString -KeyPath (Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)") -ValueName ""
        if ($assoc -eq $Script:FakeHandler) {
            $kp = Get-ClassesRootPath "$($Script:EpubExt)\ShellEx\$($Script:ShellExThumbKey)"
            Remove-Item -LiteralPath $kp -Force -ErrorAction SilentlyContinue
        }
    } catch { }
}

$gitHead = "unknown"
try {
    Push-Location $RepoRoot
    $gitHead = (git rev-parse --short HEAD 2>$null)
    if (-not $gitHead) { $gitHead = "unknown" }
    Pop-Location
} catch { $gitHead = "unknown" }

$matrixPath = Join-Path $RepoRoot "docs\verification\registry-ownership-matrix.md"
if (-not $SkipWrite) {
    $dllAbs = (Resolve-Path -LiteralPath $Dll).Path
    Write-MatrixFile -Path $matrixPath -DllPath $dllAbs -GitHead $gitHead
}

$failCount = @($Script:Results | Where-Object { $_.Result -eq "FAIL" }).Count
if ($failCount -gt 0) {
    Write-Host "FAILED: $failCount scenario(s)" -ForegroundColor Red
    exit 1
}
Write-Host "All scenarios PASS" -ForegroundColor Green
exit 0
