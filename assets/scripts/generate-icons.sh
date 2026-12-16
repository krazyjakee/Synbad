#!/usr/bin/env bash
# Regenerate the checked-in runtime / installer artwork with librsvg.
# On macOS, --icns builds just the bundle resource for signing.
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
out="$here/png"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

render() {
  rsvg-convert -w "$2" -h "$2" "$here/$1.svg" -o "$3"
}

if [[ ${1:-} != --icns ]]; then
  mkdir -p "$out"
  cp "$here/icon.svg" "$here/../site/mark.svg"
  for size in 16 24 32 48 64 128 256 512; do
    render icon "$size" "$out/synbad-$size.png"
  done
  render menu-template 36 "$out/menu-template.png"
  render macos 512 "$out/macos-512.png"

  # Supply exact 125% and 150% sizes as well as the standard Windows sizes.
  if command -v icotool >/dev/null; then
    render icon 20 "$work/20.png"
    render icon 40 "$work/40.png"
    icotool -c -o "$here/synbad.ico" \
      "$out/synbad-16.png" "$work/20.png" "$out/synbad-24.png" \
      "$out/synbad-32.png" "$work/40.png" "$out/synbad-48.png" \
      -r "$out/synbad-64.png" -r "$out/synbad-128.png" -r "$out/synbad-256.png"
  else
    echo "Skipping synbad.ico (install icoutils to regenerate it)" >&2
  fi
fi

if [[ ${1:-} == --icns ]] || command -v iconutil >/dev/null; then
  iconset="$work/synbad.iconset"
  mkdir "$iconset"
  for size in 16 32 128 256 512; do
    render macos "$size" "$iconset/icon_${size}x${size}.png"
    render macos "$((size * 2))" "$iconset/icon_${size}x${size}@2x.png"
  done
  iconutil -c icns "$iconset" -o "$here/synbad.icns"
fi
