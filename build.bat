@echo off
REM Сборка RoMulti.exe локально (нужен Rust: https://rustup.rs)
where cargo >nul 2>nul
if %errorlevel% neq 0 (
  echo Rust не найден. Установите: https://rustup.rs
  pause
  exit /b 1
)
cargo build --release
if %errorlevel% neq 0 (
  echo Сборка не удалась.
  pause
  exit /b 1
)
copy /Y target\release\RoMulti.exe dist_RoMulti.exe >nul
echo.
echo Готово: dist_RoMulti.exe
pause
