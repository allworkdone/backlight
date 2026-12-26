# Builds target\installer\Backlight-<version>-Windows-Experimental-Setup.exe
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
Set-Location $PSScriptRoot
$plist = Get-Content ../app/Resources/Info.plist -Raw
$version = [regex]::Match($plist, "CFBundleShortVersionString</key><string>([^<]+)").Groups[1].Value
# An older one must never be mistaken for the new one.
Remove-Item -Recurse -Force target/installer -ErrorAction Ignore
cargo build --release --locked
python notices.py
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp "/DVersion=$version" installer.iss
Get-Item target/release/backlight.exe, target/installer/*.exe | Format-Table Name, Length
