@echo off
REM Rebuild Jmail Android so arm64-v8a using PREBUILT openssl (docs/m1-w14b §2.3-2.4)
REM Key: OPENSSL_NO_VENDOR=1 + OPENSSL_DIR -> prebuilt, else openssl-sys tries to
REM      compile from source and dies on Strawberry perl's backslash paths.
setlocal

set "CORE=%~dp0"
set "NDK=C:\Users\ZhenAn\AppData\Local\Android\Sdk\ndk\android-ndk-r27c"
set "TC=%NDK%\toolchains\llvm\prebuilt\windows-x86_64\bin"
set "PATH=%TC%;B:\dev\.cargo\bin;%PATH%"
set "NDK_HOME=%NDK%"
set "ANDROID_NDK_HOME=%NDK%"

set "CC_aarch64_linux_android=%TC%\aarch64-linux-android21-clang.cmd"
set "AR_aarch64_linux_android=%TC%\llvm-ar.exe"

REM Prebuilt openssl for arm64 (already compiled 12-05, see docs/m1-w14b 2.3)
set "OPENSSL_DIR=%CORE%.tools\openssl-build\arm64-v8a"
set "OPENSSL_STATIC=1"
set "OPENSSL_NO_VENDOR=1"
set "AARCH64_LINUX_ANDROID_OPENSSL_NO_VENDOR=1"
set "AARCH64_LINUX_ANDROID_OPENSSL_DIR=%OPENSSL_DIR%"

cd /d "%CORE%"

echo === prebuilt openssl check ===
if not exist "%OPENSSL_DIR%\lib\libssl.a" (
  echo [FAIL] missing %OPENSSL_DIR%\lib\libssl.a
  exit /b 20
)
dir /b "%OPENSSL_DIR%\lib\libssl.a" "%OPENSSL_DIR%\lib\libcrypto.a"

echo === clear openssl-sys / libsqlite3-sys build cache ===
if exist "target\aarch64-linux-android\release\build" (
  for /d %%D in ("target\aarch64-linux-android\release\build\openssl-sys-*") do rd /s /q "%%D" 2>nul
  for /d %%D in ("target\aarch64-linux-android\release\build\libsqlite3-sys-*") do rd /s /q "%%D" 2>nul
)

echo === cargo ndk arm64-v8a ===
cargo ndk -t arm64-v8a -o "..\android\app\src\main\jniLibs" build --release --lib -p jmail-api
if errorlevel 1 exit /b 12

echo === DONE arm64 ===
exit /b 0
