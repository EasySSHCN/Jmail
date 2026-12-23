@echo off
REM ============================================================================
REM 项目协调 的 Android native 重建脚本（增量，不炸缓存）
REM   usage: _android_rebuild_so.cmd arm64|armv7
REM 关键点（每一步都是踩过的坑）：
REM   1) 必须 --lib：不带会把 dev 探测 bin 一起编，w35_html_seed 引用
REM      #[cfg(windows)] 的 DpapiStore::with_provider -> E0599
REM   2) 必须 LIBCLANG_PATH：libsqlite3-sys 的 bindgen 需要 libclang.dll
REM   3) 必须 OPENSSL_NO_VENDOR=1 + OPENSSL_DIR 指向预编译 openssl，
REM      否则 openssl-sys 走源码 Configure，Strawberry perl 反斜杠路径直接 255
REM   4) 只 clean 两个包的 target 目录（连指纹一起），不要 rd /s 手删 build 目录，
REM      否则 cargo 复用旧指纹 -> bindgen.rs 不存在
REM ============================================================================
setlocal EnableDelayedExpansion
set "CORE=%~dp0"
set "ABI=%~1"
if "%ABI%"=="" set "ABI=arm64"

set "NDK=<USERPROFILE>/<USER>\AppData\Local\Android\Sdk\ndk\android-ndk-r27c"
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
