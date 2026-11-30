@echo off
REM Bouwt SuosStorm in release-modus. Vereist Rust (https://rustup.rs) met de MSVC-toolchain.
cargo build --release
if errorlevel 1 (
  echo.
  echo Build mislukt. Zie de foutmelding hierboven.
  exit /b 1
)
echo.
echo Klaar: target\release\suosstorm.exe
