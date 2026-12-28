# Build the per-user Windows installer (P17-S1) from target/release/ledger.exe.
$ErrorActionPreference = 'Stop'
$version = (Select-String -Path crates/ledger-app/Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
dotnet tool install --global wix --version 4.0.6
if ($LASTEXITCODE -ne 0) { throw 'WiX did not install' }
& "$env:USERPROFILE\.dotnet\tools\wix.exe" build packaging/windows/ledger.wxs -arch x64 -d "Version=$version" -d "Exe=target/release/ledger.exe" -o Ledger-Setup-x64.msi
if ($LASTEXITCODE -ne 0) { throw 'the installer did not build' }
