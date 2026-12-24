//! Extract a local program's embedded icon without launching it.
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::path::{Component, Path, Prefix};
use windows::{
    Win32::{
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
        },
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON}},
    },
    core::PCWSTR,
};

const EDGE: i32 = 32;

pub fn executable_png(path: &str) -> Option<Vec<u8>> {
    let file = Path::new(path);
    let Some(Component::Prefix(prefix)) = file.components().next() else { return None };
    if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        || !file.is_absolute()
        || !file.extension()?.eq_ignore_ascii_case("exe")
        || path.contains('\0')
        || !file.is_file()
    {
        return None;
    }
    let name: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut icon = HICON::default();
    // SAFETY: The terminated path and output live through the call. This
    // function owns the returned handle and frees it on both render paths.
    let pixels = unsafe {
        if ExtractIconExW(PCWSTR(name.as_ptr()), 0, Some(&mut icon), None, 1) != 1 || icon.is_invalid() {
            return None;
        }
        let pixels = draw(icon);
        let _ = DestroyIcon(icon);
        pixels?
    };
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&pixels, EDGE as u32, EDGE as u32, ExtendedColorType::Rgba8)
        .ok()?;
    Some(png)
}

fn draw(icon: HICON) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: EDGE,
            biHeight: -EDGE,
            biBitCount: 32,
            biPlanes: 1,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let count = (4 * EDGE * EDGE) as usize;
    // SAFETY: The top-down 32-bit DIB has exactly count bytes with no
    // row padding. Copy before restoring the DC and deleting the bitmap.
    let mut pixels = unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() || bits.is_null() {
            if !dc.is_invalid() {
                let _ = DeleteDC(dc);
            }
            let _ = DeleteObject(bitmap.into());
            return None;
        }
        let old = SelectObject(dc, bitmap.into());
        let result = if old.is_invalid() {
            None
        } else {
            std::ptr::write_bytes(bits.cast::<u8>(), 0, count);
            let drawn = DrawIconEx(dc, 0, 0, icon, EDGE, EDGE, 0, None, DI_NORMAL).is_ok();
            let pixels = drawn.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), count).to_vec());
            SelectObject(dc, old);
            pixels
        };
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        result?
    };
    let has_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        if !has_alpha {
            p[3] = 255;
        } else if p[3] != 0 {
            let alpha = u16::from(p[3]);
            for channel in &mut p[..3] {
                *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }
    Some(pixels)
}
