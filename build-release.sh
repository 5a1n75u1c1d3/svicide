#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-1.0.0}"
REPO="$HOME/src/svicide"
SRC_RT="$HOME/Downloads/victory-bogdy-v2.4"
DIST="$HOME/dist-svicide"
APPDIR="$DIST/sVIcide.AppDir"
WINDIR="$DIST/sVIcide-${VERSION}-windows-x86_64"
LINUXDIR="$DIST/sVIcide-${VERSION}-linux-x86_64"
RT="$DIST/runtime-x86_64"
SQFS="$DIST/sVIcide.squashfs"

nix-shell -p rustup pkgsCross.mingwW64.buildPackages.gcc pkgsCross.mingwW64.windows.pthreads squashfsTools curl jq gnutar gzip zip coreutils findutils rsync --run "
set -euo pipefail
export RUSTUP_HOME=\"\$HOME/.rustup\"
export CARGO_HOME=\"\${CARGO_HOME:-\$HOME/.cargo}\"

test -d \"$SRC_RT\" || { echo 'ERROR: No existe $SRC_RT con el runtime base'; exit 1; }

rm -rf \"$WINDIR\" \"$LINUXDIR\" \"$APPDIR/usr/share/svicide\"
mkdir -p \"$APPDIR/usr/bin\" \"$APPDIR/usr/share/svicide\" \"$WINDIR\" \"$LINUXDIR\"

sync_runtime_payload() {
  local DEST=\"\$1\"
  rsync -a --delete \"$SRC_RT/\" \"\$DEST/\"

  if [ -f \"\$DEST/victory-amd.exe\" ]; then
    mv -f \"\$DEST/victory-amd.exe\" \"\$DEST/svicide-runtime.exe\"
  fi
  if [ -f \"\$DEST/backup-orig/victory-amd.exe\" ]; then
    mv -f \"\$DEST/backup-orig/victory-amd.exe\" \"\$DEST/backup-orig/svicide-runtime.exe\"
  fi
  if [ -f \"\$DEST/mods_disabled/BogdyMenu.asi\" ]; then
    mv -f \"\$DEST/mods_disabled/BogdyMenu.asi\" \"\$DEST/mods_disabled/sVIcideMenu.asi\"
  fi
  if [ -f \"\$DEST/mods/BogdyMenu.asi\" ]; then
    mv -f \"\$DEST/mods/BogdyMenu.asi\" \"\$DEST/mods/sVIcideMenu.asi\"
  fi
  if [ -d \"\$DEST/mods/BogdyMenu\" ]; then
    mv -f \"\$DEST/mods/BogdyMenu\" \"\$DEST/mods/sVIcideMenu\"
  fi

  cp -f \"$REPO/LICENSE\" \"\$DEST/LICENSE\"
  cp -f \"$REPO/THIRD_PARTY_LICENSES.md\" \"\$DEST/THIRD_PARTY_LICENSES.md\"
  cp -f \"$REPO/README.md\" \"\$DEST/README.md\"
}

echo '==> [1/4] Compilando binario nativo Linux (release) y armando paquete completo...'
cargo build --release --manifest-path \"$REPO/apps/launcher/Cargo.toml\"
sync_runtime_payload \"$LINUXDIR\"
cp -f \"$REPO/target/release/svicide-launcher\" \"$LINUXDIR/svicide-launcher\"
chmod +x \"$LINUXDIR/svicide-launcher\"
rm -f \"$DIST/sVIcide-${VERSION}-linux-x86_64.tar.gz\"
tar -czf \"$DIST/sVIcide-${VERSION}-linux-x86_64.tar.gz\" -C \"$DIST\" \"sVIcide-${VERSION}-linux-x86_64\"

echo '==> [2/4] Compilando ejecutable nativo Windows y armando ZIP completo...'
rustup target add x86_64-pc-windows-gnu >/dev/null
PTHREAD_LIB=\"\$(find /nix/store -maxdepth 3 -name 'libpthread*.a' 2>/dev/null | xargs -r dirname | head -n 1)\"
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
RUSTFLAGS=\"\${PTHREAD_LIB:+-L native=\$PTHREAD_LIB}\" \
  cargo build --release --target x86_64-pc-windows-gnu --manifest-path \"$REPO/apps/launcher/Cargo.toml\"
sync_runtime_payload \"$WINDIR\"
cp -f \"$REPO/target/x86_64-pc-windows-gnu/release/svicide-launcher.exe\" \"$WINDIR/svicide-launcher.exe\"
rm -f \"$DIST/sVIcide-${VERSION}-windows-x86_64.zip\"
(cd \"$DIST\" && zip -rq \"sVIcide-${VERSION}-windows-x86_64.zip\" \"sVIcide-${VERSION}-windows-x86_64\")

echo '==> [3/4] Generando AppImage Type 2 completo...'
cp -f \"$REPO/target/release/svicide-launcher\" \"$APPDIR/usr/bin/svicide-launcher\"
chmod +x \"$APPDIR/usr/bin/svicide-launcher\"
sync_runtime_payload \"$APPDIR/usr/share/svicide\"

if [ ! -s \"$RT\" ]; then
  URL=\$(curl -fsSL 'https://api.github.com/repos/AppImage/type2-runtime/releases/latest' | jq -r '.assets[] | select(.name == \"runtime-x86_64\") | .browser_download_url' | head -n 1)
  test -n \"\$URL\"
  curl -fsSL \"\$URL\" -o \"$RT\"
  chmod +x \"$RT\"
fi

mksquashfs \"$APPDIR\" \"$SQFS\" -root-owned -noappend -b 1048576 -comp zstd >/dev/null
cat \"$RT\" \"$SQFS\" > \"$DIST/sVIcide-${VERSION}-x86_64.AppImage\"
chmod +x \"$DIST/sVIcide-${VERSION}-x86_64.AppImage\"
rm -f \"$SQFS\"

echo '==> [4/4] Generando SHA256SUMS y verificando artefactos en $DIST:'
(
  cd \"$DIST\"
  sha256sum \"sVIcide-${VERSION}-x86_64.AppImage\" \
            \"sVIcide-${VERSION}-linux-x86_64.tar.gz\" \
            \"sVIcide-${VERSION}-windows-x86_64.zip\" > SHA256SUMS
  sha256sum -c SHA256SUMS
)
ls -lh \"$DIST/sVIcide-${VERSION}-linux-x86_64.tar.gz\" \
       \"$DIST/sVIcide-${VERSION}-windows-x86_64.zip\" \
       \"$DIST/sVIcide-${VERSION}-x86_64.AppImage\" \
       \"$DIST/SHA256SUMS\"
"
