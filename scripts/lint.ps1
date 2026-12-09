param(
    [switch]$Test
)

$ErrorActionPreference = 'Stop'
$env:RUSTUP_HOME = 'D:\Rust\rustup'
$env:CARGO_HOME = 'D:\Rust\cargo'
$env:PATH = "D:\Rust\mingw\bin;D:\Rust\cargo\bin;$env:PATH"

$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

function Invoke-Cargo([string[]]$CargoArgs) {
    $proc = Start-Process cargo -ArgumentList $CargoArgs -NoNewWindow -PassThru
    try { $proc.PriorityClass = 'BelowNormal' } catch {}
    $proc.WaitForExit()
    return $proc.ExitCode
}

$code = Invoke-Cargo @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings')
if ($code -ne 0) { exit $code }

if ($Test) {
    $code = Invoke-Cargo @('test', '--workspace')
    if ($code -ne 0) { exit $code }
}

exit 0
