$ErrorActionPreference = 'Stop'
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --manifest-path trayhook\Cargo.toml --release
Copy-Item trayhook\target\release\trayhook.dll src\data\trayhook.dll -Force
Write-Host "已更新 src\data\trayhook.dll"
