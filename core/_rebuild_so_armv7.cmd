@echo off
REM Rebuild armeabi-v7a so. NOTE: armv7 openssl prebuild uses no-asm (docs m1-w14b K9).
setlocal
set "CORE=%~dp0"
set "NDK=C:\Users\ZhenAn\AppData\Local\Android\Sdk\ndk\android-ndk-r27c"
set "TC=%NDK%\toolchains\llvm\prebuilt\windows-x86_64\bin"
set "PATH=%TC%;B:\dev\.cargo\bin;%PATH%"
set "NDK_HOME=%NDK%"
set "ANDROID_NDK_HOME=%NDK%"

set "CC_armv7_linux_androideabi=%TC%\armv7a-linux-androideabi21-clang.cmd"
set "AR_armv7_linux_androideabi=%TC%\llvm-ar.exe"

set "OPENSSL_DIR=%CORE%.tools\openssl-build\armeabi-v7a"
set "OPENSSL_STATIC=1"
set "OPENSSL_NO_VENDOR=1"
set "ARMV7_LINUX_ANDROIDEABI_OPENSSL_NO_VENDOR=1"
set "ARMV7_LINUX_ANDROIDEABI_OPENSSL_DIR=%OPENSSL_DIR%"

cd /d "%CORE%"

echo === prebuilt openssl (armv7) ===
if not exist "%OPENSSL_DIR%\lib\libcrypto.a" (
  echo [FAIL] missing %OPENSSL_DIR%\lib\libcrypto.a
  exit /b 30
)
dir /b "%OPENSSL_DIR%\lib\libcrypto.a"

echo === clear cache ===
if exist "target\armv7-linux-androideabi\release\build" (
  for /d %%D in ("target\armv7-linux-androideabi\release\build\openssl-sys-*") do rd /s /q "%%D" 2>nul
  for /d %%D in ("target\armv7-linux-androideabi\release\build\libsqlite3-sys-*") do rd /s /q "%%D" 2>nul
)

echo === cargo ndk armeabi-v7a ===
cargo ndk -t armeabi-v7a -o "..\android\app\src\main\jniLibs" build --release --lib -p jmail-api
if errorlevel 1 exit /b 31

echo === DONE armv7 ===
exit /b 0
