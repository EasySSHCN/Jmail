@echo off
REM Verify binding is same-source as the freshly built arm64 so.
REM docs/m1-w14b: bindgen from the .so must byte-match core/bindings/android/uniffi.
setlocal
set "CORE=%~dp0"
set "NDK=<USERPROFILE>/<USER>\AppData\Local\Android\Sdk\ndk\android-ndk-r27c"
set "TC=%NDK%\toolchains\llvm\prebuilt\windows-x86_64\bin"
set "PATH=%TC%;<BUILD_ROOT>\.cargo\bin;%PATH%"

set "SO=%CORE%target\aarch64-linux-android\release\libjmail_api.so"
set "OUT=%CORE%\.tmp\bindgen-verify"

cd /d "%CORE%"

echo === so ===
if not exist "%SO%" ( echo [FAIL] so missing: %SO% & exit /b 21 )
dir /b "%SO%"

if exist "%OUT%" rd /s /q "%OUT%"
mkdir "%OUT%"

echo === bindgen from so ===
target\release\uniffi-bindgen.exe generate --library "%SO%" --language kotlin --out-dir "%OUT%"
if errorlevel 1 ( echo [FAIL] bindgen failed & exit /b 22 )

echo === DONE bindgen ===
exit /b 0
