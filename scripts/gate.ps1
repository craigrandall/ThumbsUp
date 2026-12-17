#Requires -Version 5.1
<#
.SYNOPSIS
  Local code gate for thumbsup-shell (fmt + tests). Distinct from HKCU matrix / MSI.

.USAGE
  .\scripts\gate.ps1

.NOTES
  $ErrorActionPreference = "Stop" does NOT terminate on native nonzero exit codes.
  This script checks $LASTEXITCODE after every native command and exits immediately.
#>

[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"

function Assert-NativeSuccess {
    param(
        [Parameter(Mandatory = $true)][string] $Step,
        [Parameter(Mandatory = $false)][int] $Code = $LASTEXITCODE
    )
    if ($null -eq $Code) { $Code = 0 }
    if ($Code -ne 0) {
        Write-Error "Gate failed at step '$Step' with exit code $Code"
        exit $Code
    }
}

Write-Host "=== gate: cargo fmt --all -- --check ==="
cargo fmt --all -- --check
Assert-NativeSuccess -Step "cargo fmt"

Write-Host "=== gate: cargo clippy -p thumbsup-shell -- -D warnings ==="
cargo clippy -p thumbsup-shell -- -D warnings
Assert-NativeSuccess -Step "cargo clippy"

Write-Host "=== gate: cargo test -p thumbsup-shell --lib ==="
cargo test -p thumbsup-shell --lib
Assert-NativeSuccess -Step "cargo test --lib"

Write-Host "=== gate: cuv run scripts/check-comment-ratchet.py ==="
uv run scripts/check-comment-ratchet.py
Assert-NativeSuccess -Step "comment ratchet"

Write-Host "=== gate: OK ==="
exit 0
