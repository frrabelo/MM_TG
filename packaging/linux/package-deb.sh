#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-1.0.0}"
ARCH="${2:-amd64}"
STAGE="dist/deb/xerife-teledisco_${VERSION}_${ARCH}"

rm -rf "$STAGE"
mkdir -p \
  "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/libexec/xerife-teledisco" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/doc/xerife-teledisco" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps"

install -m 0755 target/release/xerife-desktop "$STAGE/usr/bin/xerife-desktop"
install -m 0755 mtproto-daemon/bin/teledisco-cli "$STAGE/usr/bin/teledisco-cli"
install -m 0755 mtproto-daemon/bin/teledisco-mtproto "$STAGE/usr/libexec/xerife-teledisco/teledisco-mtproto"

if [[ -f "vendor/linux/rclone" ]]; then
  install -m 0755 vendor/linux/rclone "$STAGE/usr/libexec/xerife-teledisco/rclone"
fi

install -m 0644 packaging/linux/xerife-teledisco.desktop "$STAGE/usr/share/applications/xerife-teledisco.desktop"
install -m 0644 LICENSES/LICENSE "$STAGE/usr/share/doc/xerife-teledisco/copyright"
install -m 0644 LICENSES/THIRD-PARTY-NOTICES.md "$STAGE/usr/share/doc/xerife-teledisco/THIRD-PARTY-NOTICES.md"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: xerife-teledisco
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${ARCH}
Maintainer: MauMauGram Maintainers <support@xerifetech.local>
Depends: fuse3, libfuse3-3, ffmpeg, libsqlite3-0, libsecret-1-0, libayatana-appindicator3-1 | libappindicator3-1, xdg-utils
Recommends: libvulkan1
Description: MauMauGram - Xerife TeleDisco + CloneChat (Rust + Go)
 Monte qualquer canal ou forum do Telegram como unidade FUSE3 no Linux
 Debian/ZorinOS e clone/espelhe chats com interface nativa Rust sem JS.
EOF

dpkg-deb --build --root-owner-group "$STAGE"
echo "Pacote .deb gerado em ${STAGE}.deb"
