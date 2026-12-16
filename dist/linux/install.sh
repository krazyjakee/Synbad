#!/usr/bin/env bash
# Install Synbad as a per-user systemd service.
#
# Builds the release binaries, drops them into ~/.local/bin, installs the
# user-level systemd unit, and enables it so `synbadd` autostarts at login.
# Re-running is safe; it reinstalls in place.

set -euo pipefail

INSTALL_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"

if [[ -d "$INSTALL_DIR/icons" ]]; then
    # Prebuilt tarball.
    binaries="$INSTALL_DIR/.."
    icons="$INSTALL_DIR/icons"
else
    echo "[synbad] building release binaries"
    cd "$INSTALL_DIR/../.."
    cargo build --release --target-dir target -p synbadd -p synbad-gui --features synbad-gui/tray
    binaries=target/release
    icons=assets/png
fi

echo "[synbad] installing binaries to ${BIN_DIR}"
mkdir -p "${BIN_DIR}"
install -m 755 "$binaries/synbadd" "${BIN_DIR}/synbadd"
install -m 755 "$binaries/synbad-gui" "${BIN_DIR}/synbad-gui"

echo "[synbad] installing desktop launcher and icons"
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "$icons/synbad-$size.png" \
        "$DATA_DIR/icons/hicolor/${size}x${size}/apps/synbad.png"
done
mkdir -p "$DATA_DIR/applications"
# Desktop sessions don't necessarily put ~/.local/bin on PATH.
sed "s#^Exec=.*#Exec=\"$BIN_DIR/synbad-gui\"#" "$INSTALL_DIR/synbad.desktop" \
    > "$DATA_DIR/applications/synbad.desktop"

echo "[synbad] installing systemd user unit"
mkdir -p "${SYSTEMD_USER_DIR}"
# The shipped unit points at the .deb's /usr/bin; retarget it at our copy.
sed "s#^ExecStart=.*#ExecStart=${BIN_DIR}/synbadd#" \
    "$INSTALL_DIR/synbadd.service" >"${SYSTEMD_USER_DIR}/synbadd.service"
chmod 644 "${SYSTEMD_USER_DIR}/synbadd.service"

# `daemon-reload` so systemd picks up the new unit; `enable --now` makes it
# autostart at login *and* starts it immediately.
systemctl --user daemon-reload
systemctl --user enable --now synbadd.service

echo
echo "[synbad] installed. Useful commands:"
echo "  systemctl --user status synbadd"
echo "  journalctl --user -u synbadd -f"
echo "  systemctl --user restart synbadd"
