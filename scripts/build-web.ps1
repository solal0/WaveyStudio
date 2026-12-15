# Builds waveyview's browser version into crates/wavey_viewer/web/pkg, see
# build-web.sh for the prerequisites and why it is `cargo rustc`.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
cargo rustc -p wavey_viewer --lib --release --target wasm32-unknown-unknown --crate-type cdylib
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
wasm-bindgen --target web --no-typescript --out-dir crates/wavey_viewer/web/pkg "$target/wasm32-unknown-unknown/release/wavey_viewer.wasm"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Output "built crates/wavey_viewer/web - serve it with: waveyview --serve crates/wavey_viewer/web [place.rbxl]"
