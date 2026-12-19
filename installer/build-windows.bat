@echo off
cd /d "%~dp0"
where cargo >nul 2>nul || (echo Install Rust from https://rustup.rs/ and restart this terminal. & exit /b 1)
cargo test --release || exit /b 1
cargo build --release || exit /b 1
if not exist dist mkdir dist
copy /Y target\release\nightwell-installer.exe dist\Nightwell-Installer.exe
if exist Nightwell-Music.ipa copy /Y Nightwell-Music.ipa dist\
echo Ready: dist\Nightwell-Installer.exe
pause
