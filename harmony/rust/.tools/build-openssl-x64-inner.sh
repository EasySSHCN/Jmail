#!/bin/bash
# UPDSIG-20261209 ?????????openssl x86_64 OHOS prebuild???msys ????????????????????????
# ??? build-openssl-x64.ps1 ???????????? Configure+make ??????????????? bash ????????? cd ????????????
# ?????? PS spawn make ??? CWD ????????????????????? -Iinclude ????????????????????????????????????
set -e
TOOLS='B:/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools'
NDK='C:/Program Files/Huawei/DevEco Studio/sdk/default/openharmony'
SRC="$TOOLS/openssl-src-x64"
INSTALL="$TOOLS/openssl-install-x64"
CYGSRC='/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/openssl-src-x64'
CYGNDK='/c/Program Files/Huawei/DevEco Studio/sdk/default/openharmony'
LLVM="$CYGNDK/native/llvm/bin"

export PATH='/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/msys64/usr/bin:/c/Program Files/Git/cmd:/usr/bin:/bin'
export PERL5LIB='/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/msys64/locale-libs'
export OPENSSL_SRC_PERL='/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/msys64/usr/bin/perl.exe'
export PERL='/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/msys64/usr/bin/perl.exe'

cd "$CYGSRC"
CC="$LLVM/clang.exe"
AR="$LLVM/llvm-ar.exe"
RANLIB="$LLVM/llvm-ranlib.exe"
SYSROOT="$CYGNDK/native/sysroot"
CFLAGS="--target=x86_64-linux-ohos --sysroot=$SYSROOT -D__MUSL__ -O2 -fPIC"

echo "==> Configure linux-x86_64 (cyg src=$CYGSRC)"
/usr/bin/perl ./Configure linux-x86_64 \
  "--prefix=$INSTALL" \
  "--openssldir=$INSTALL/ssl" \
  no-shared no-module no-tests no-comp no-zlib no-zlib-dynamic \
  --libdir=lib no-ssl3 no-md2 no-rc5 no-weak-ssl-ciphers no-camellia no-idea no-seed \
  CC="$CC" CFLAGS="$CFLAGS" AR="$AR" RANLIB="$RANLIB" \
  PERL=/b/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/harmony/rust/.tools/msys64/usr/bin/perl.exe

echo "==> make -j8 build_sw"
make -j8 build_sw
echo "==> make install_sw"
make install_sw || make install_dev

echo "==> verify"
ls -la "$INSTALL/lib/" | head -8
"$LLVM/llvm-readobj.exe" --file-headers "$INSTALL/lib/libcrypto.a" | grep -E 'Machine|Class' || true
echo 'OPENSSL-X64 BUILD OK'
