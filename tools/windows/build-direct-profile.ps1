# Build only; no installation, registry changes, code signing or automatic launch.
[CmdletBinding()]
param([string]$Out = "direct-profile-portable")
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Join-Path $PSScriptRoot '..\..')
$root = (Get-Location).Path
if ($Out -match '[\\/:]' -or $Out -in @('','.','..')) { throw 'Out must be a new directory name in the source checkout.' }
$dest = Join-Path $root $Out
if (Test-Path -LiteralPath $dest) { throw "Refusing to overwrite an existing folder: $dest" }
if (!(Test-Path -LiteralPath 'src/opencloud_auth.rs')) { throw 'Missing direct-auth source.' }
if (!(Get-Command cl.exe -ErrorAction SilentlyContinue) -or !(Get-Command link.exe -ErrorAction SilentlyContinue)) { throw 'Use an MSVC x64 Developer PowerShell with a Windows SDK.' }
Get-Command cargo.exe -ErrorAction Stop | Out-Null
if ((rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') { throw 'The x64 MSVC Rust host toolchain is required.' }
$env:CARGO_BUILD_JOBS = '1'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_TARGET_DIR = Join-Path $root 'target-direct'
$p=[System.Diagnostics.Process]::GetCurrentProcess()
$priority = $p.PriorityClass
try {
    $p.PriorityClass = 'BelowNormal'
    & cargo test --locked --profile release -p rustudio-account --lib direct_oauth_guards -j 1
    if ($LASTEXITCODE -ne 0) { throw 'Native legacy-account guard tests failed.' }
    & cargo test --locked --profile release --manifest-path qa/direct-profile/Cargo.toml -j 1
    if ($LASTEXITCODE -ne 0) { throw 'Native OAuth tests failed.' }
    & cargo build --locked --release -p rustudio --bin rustudio -j 1
    if ($LASTEXITCODE -ne 0) { throw 'Native RuStudio build failed.' }
    & cargo build --locked --release --manifest-path tools/rustudio-local-agent/Cargo.toml -j 1
    if ($LASTEXITCODE -ne 0) { throw 'Native local automation CLI build failed.' }
} finally { $p.PriorityClass=$priority }
New-Item -ItemType Directory -Path $dest | Out-Null
Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\rustudio.exe'),'api-dump.json','LICENSE','CREDITS.md','NOTICE.md','docs\OPEN_CLOUD_LOGIN.md','docs\OPEN_CLOUD_SNAPSHOTS.md','docs\LOCAL_AUTOMATION.md','tools\windows\Open-RuStudio-Local.cmd' -Destination $dest
Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'release\rustudio-local-agent.exe') -Destination $dest
$testFolder = Join-Path $dest 'offline-test'
New-Item -ItemType Directory -Path $testFolder | Out-Null
Copy-Item -LiteralPath (Join-Path $dest 'rustudio.exe'),(Join-Path $dest 'api-dump.json') -Destination $testFolder
Copy-Item -Recurse -LiteralPath 'tools\agent_local' -Destination (Join-Path $dest 'agent-local')
# No optional third-party plugins or stock installer are installed automatically.
$lines = Get-ChildItem -LiteralPath $dest -File -Recurse | Sort-Object FullName | ForEach-Object {
    $relative = $_.FullName.Substring($dest.Length+1)
    "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $relative"
}
$lines | Set-Content -Encoding ascii -LiteralPath (Join-Path $dest 'SHA256SUMS')
Write-Host "Portable files ready: $dest"
