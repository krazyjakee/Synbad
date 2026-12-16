//! Embedded artwork also used by the native installers. Portable binaries
//! must work without a resource directory or a particular working directory.
use egui::{ColorImage, Context, IconData, TextureHandle, TextureOptions};

fn decode(bytes: &[u8]) -> IconData {
    eframe::icon_data::from_png_bytes(bytes).expect("valid embedded Synbad PNG")
}

pub fn window() -> IconData {
    // eframe replaces even the running .app's Dock icon. Match the inset
    // canvas used by the ICNS so the icon doesn't jump in size at launch.
    #[cfg(target_os = "macos")]
    let png = include_bytes!("../../../assets/png/macos-512.png");
    #[cfg(not(target_os = "macos"))]
    let png = include_bytes!("../../../assets/png/synbad-256.png");
    decode(png)
}

#[cfg(all(feature = "tray", windows))]
pub fn tray() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
    // SAFETY: Read-only system metric. Load the matching DPI variant from
    // the executable's first icon group instead of resampling a bitmap.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) } as u32;
    tray_icon::Icon::from_resource(1, Some((size, size)))
}

#[cfg(all(feature = "tray", target_os = "linux"))]
pub fn indicator_path() -> std::io::Result<std::path::PathBuf> {
    // The panel runs in a separate process. Give it a stable absolute
    // filename even when running an unpacked binary without a theme install.
    let dir = gtk::glib::user_cache_dir().join("synbad");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("synbad.png");
    std::fs::write(&path, include_bytes!("../../../assets/png/synbad-64.png"))?;
    Ok(path)
}

#[cfg(all(feature = "tray", target_os = "macos"))]
pub fn tray() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    let icon = decode(include_bytes!("../../../assets/png/menu-template.png"));
    tray_icon::Icon::from_rgba(icon.rgba, icon.width, icon.height)
}

pub fn sidebar(ctx: &Context) -> TextureHandle {
    let icon = decode(include_bytes!("../../../assets/png/synbad-64.png"));
    let size = [icon.width as usize, icon.height as usize];
    ctx.load_texture(
        "Synbad",
        ColorImage::from_rgba_unmultiplied(size, &icon.rgba),
        TextureOptions::LINEAR,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_art_has_transparent_corners_and_opaque_tile() {
        let sizes = [16, 24, 32, 48, 64, 128, 256, 512];
        let desktop = sizes.map(|size| ("synbad", size));
        for (name, side) in desktop.into_iter().chain([("macos", 512)]) {
            let path = format!("../../assets/png/{name}-{side}.png");
            let icon = decode(&std::fs::read(path).unwrap());
            assert_eq!((icon.width, icon.height), (side, side));
            let center = ((side / 2) * side + side / 2) as usize;
            assert_eq!(icon.rgba[3], 0);
            assert_eq!(icon.rgba[4 * center + 3], 255);
        }
        assert!(window().width >= 256);
    }

    #[test]
    fn menu_bar_is_a_retina_alpha_mask() {
        let icon = decode(include_bytes!("../../../assets/png/menu-template.png"));
        assert_eq!((icon.width, icon.height), (36, 36));
        let mut ink = 0;
        for pixel in icon.rgba.chunks_exact(4) {
            assert_eq!(&pixel[..3], &[0, 0, 0]);
            ink += u32::from(pixel[3]);
        }
        let coverage = ink as f32 / (255. * 36. * 36.);
        assert!((0.15..0.5).contains(&coverage), "coverage: {coverage}");
    }

    #[cfg(all(feature = "tray", not(target_os = "linux")))]
    #[test]
    fn native_tray_icon_loads() {
        tray().unwrap();
    }
}
