$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo build --locked --release --message-format=short
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
