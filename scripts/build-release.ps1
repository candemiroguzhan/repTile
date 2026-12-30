. "$PSScriptRoot/setup-dev.ps1"
$ErrorActionPreference='Continue'
npm.cmd ci
if($LASTEXITCODE){throw 'npm ci failed'}
cargo build --locked --release -p reptile
if($LASTEXITCODE){throw 'CLI build failed'}
npm.cmd run tauri build
if($LASTEXITCODE){throw 'Windows packaging failed'}