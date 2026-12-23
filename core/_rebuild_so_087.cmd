@echo off
REM ============================================================================
REM 项目协调 ??Android native ????????????????????REM   usage: _android_rebuild_so.cmd arm64|armv7
REM ???????????????????????REM   1) ??? --lib????????dev ??? bin ???????35_html_seed ???
REM      #[cfg(windows)] ??DpapiStore::with_provider -> E0599
REM   2) ??? LIBCLANG_PATH??ibsqlite3-sys ??bindgen ????libclang.dll
REM   3) ??? OPENSSL_NO_VENDOR=1 + OPENSSL_DIR ????????openssl??REM      ??? openssl-sys ?????Configure??trawberry perl ???????????255
REM   4) ??clean ?????? target ???????????????????rd /s ??? build ?????REM      ??? cargo ????????-> bindgen.rs ?????REM ============================================================================
setlocal EnableDelayedExpansion
set "CORE=%~dp0"
set "ABI=%~1"
if "%ABI%"=="" set "ABI=arm64"

set "NDK=<BUILD_ROOT>\android-sdk\ndk\android-ndk-r27c"
set "TC=%NDK%\toolchains\llvm\prebuilt\windows-x86_64\bin"
set "PATH=%TC%;<BUILD_ROOT>\.cargo\bin;%PATH%"
set "NDK_HOME=%NDK%"
set "ANDROID_NDK_HOME=%NDK%"
set "LIBCLANG_PATH=%TC%"

if /i "%ABI%"=="arm64" (
  set "TRIPLE=aarch64-linux-android"
  set "NDKT=arm64-v8a"
  set "OPENSSL_DIR=%CORE%.tools\openssl-build\arm64-v8a"
  set "CC=%TC%\aarch64-linux-android21-clang.cmd"
) else (
  set "TRIPLE=armv7-linux-androideabi"
  set "NDKT=armeabi-v7a"
  set "OPENSSL_DIR=%CORE%.tools\openssl-build\armeabi-v7a"
  set "CC=%TC%\armv7a-linux-androideabi21-clang.cmd"
)

set "OPENSSL_NO_VENDOR=1"
set "OPENSSL_STATIC=1"
set "AR=%TC%\llvm-ar.exe"

echo === [%ABI%] triple=%TRIPLE% openssl=%OPENSSL_DIR% ===
if not exist "%OPENSSL_DIR%\lib\libcrypto.a" (
  echo [FAIL] missing %OPENSSL_DIR%\lib\libcrypto.a
  exit /b 20
)
if not exist "%TC%\libclang.dll" (
  echo [FAIL] missing %TC%\libclang.dll  ^(LIBCLANG_PATH^)
  exit /b 21
)

cd /d "%CORE%"

echo === [%ABI%] clean openssl-sys / libsqlite3-sys (with fingerprints) ===
cargo clean -p openssl-sys --release --target %TRIPLE%
cargo clean -p libsqlite3-sys --release --target %TRIPLE%

echo === [%ABI%] cargo ndk build --lib ===
cargo ndk -t %NDKT% -o "..\android\app\src\main\jniLibs" build --release -p jmail-api --lib
if errorlevel 1 (
  echo [FAIL] cargo ndk build failed for %ABI%
  exit /b 12
)

echo === [%ABI%] verify copied .so ===
dir /b ..\android\app\src\main\jniLibs\%NDKT%\libjmail_api.so
for %%F in ("..\android\app\src\main\jniLibs\%NDKT%\libjmail_api.so") do (
  echo size=%%~zF  mtime=%%~tF
  certutil -hashfile "%%~fF" SHA256 | findstr /r /v "hash CertUtil"
)
echo === [%ABI%] DONE ===
exit /b 0
