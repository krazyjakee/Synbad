<p align="center">
  <img src="logo.svg" alt="Synbad" width="520">
</p>

# Synbad brand assets

The runtime artwork is checked in so a clean Cargo build and the native
installers use the same mark. Keep the gap between displays legible at 16 px.

| File | Where it appears |
|------|------------------|
| [icon.svg](icon.svg) | Master for the two-screen app icon and [site favicon](../site/mark.svg) |
| [macos.svg](macos.svg) | Inset version for Finder and the Dock |
| [menu-template.svg](menu-template.svg) | Transparent 18-point mask tinted by the macOS menu bar |
| [png/](png/) | Linux desktop, panel, native windows, Dock and sidebar |
| [synbad.ico](synbad.ico) | Windows executables, taskbar, notification area and MSI |
| [logo.svg](logo.svg) | Mark and wordmark for documentation |

## Regenerating

Install `librsvg2-bin` and `icoutils` on Linux or WSL, or `librsvg` and
`icoutils` with Homebrew. Run the generator from the repository root and
include the updated PNG and ICO files with changes to the vector masters. Keep the inline mark in `logo.svg` in sync for Markdown previews.

```sh
bash assets/scripts/generate-icons.sh
cargo test -p synbad-gui --features tray icons::
```

On macOS, `bash assets/scripts/generate-icons.sh --icns` creates the 1× and
2× representations for the app bundle using `iconutil`. The release workflow
and local installer run this before signing.

## Brand colors

| Token        | Hex       | Use |
|--------------|-----------|-----|
| Primary 600  | `#7c3aed` | Brand gradient start (violet) |
| Primary 700  | `#2563eb` | Brand gradient end (blue) |
| Accent       | `#5e43d5` | Tile midpoint and active navigation |
| Surface      | `#ffffff` | Screen fills on the mark |
| Ink          | `#0f172a` | Body text on light backgrounds |
| Muted        | `#475569` | Secondary text / taglines |

## Usage rules (Synbad mark only)

The Synbad mark and wordmark are licensed alongside the source ([MIT](../LICENSE))
for documentation, packaging, and distributions of Synbad itself. Don't use
them to suggest endorsement of unrelated projects, and don't pair the mark
with "Synergy" branding — see [docs/LICENSING.md](../docs/LICENSING.md) for
trademark constraints around the upstream Symless mark.
