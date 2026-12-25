//! Zero-dependency native Windows executable icon extractor with bounded LRU-style cache.
//! Extracts real small (16×16 / 20×20) app icons via `SHGetFileInfoW`, identical to Task Manager.

use egui::{Color32, Context, Stroke, TextureHandle, Ui, Vec2};
use std::collections::HashMap;

const MAX_CACHED_ICONS: usize = 128;
const MAX_EXTRACTS_PER_FRAME: usize = 2;

pub struct AppIconCache {
    textures: HashMap<String, Option<TextureHandle>>,
    extracts_this_frame: usize,
}

impl AppIconCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::with_capacity(64),
            extracts_this_frame: 0,
        }
    }

    /// Call once at the start of each frame to cap icon extraction work per frame.
    pub fn begin_frame(&mut self) {
        self.extracts_this_frame = 0;
    }

    /// Draw the real native OS icon for `exe_path`, falling back to a clean letter badge.
    pub fn draw_icon(
        &mut self,
        ctx: &Context,
        ui: &mut Ui,
        name: &str,
        exe_path: &str,
        size: f32,
    ) {
        if !exe_path.is_empty() {
            if let Some(entry) = self.textures.get(exe_path) {
                if let Some(tex) = entry {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    return;
                }
            } else if self.extracts_this_frame < MAX_EXTRACTS_PER_FRAME {
                self.extracts_this_frame += 1;
                if self.textures.len() >= MAX_CACHED_ICONS {
                    // Evict one arbitrary entry only when at cap to keep RAM strictly bounded.
                    if let Some(k) = self.textures.keys().next().cloned() {
                        self.textures.remove(&k);
                    }
                }
                let tex = extract_exe_icon(ctx, exe_path);
                let ok = tex.is_some();
                let key = exe_path.to_string();
                if let Some(ref t) = tex {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                    ui.painter().image(
                        t.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                self.textures.insert(key, tex);
                if ok {
                    return;
                }
            } else {
                // Defer remaining extractions to the next frame for zero scroll stutter.
                ctx.request_repaint();
            }
        }
        draw_fallback_badge(ui, name, size);
    }
}

fn draw_fallback_badge(ui: &mut Ui, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let lower = name.to_lowercase();
    let color = if lower.contains("svchost") || lower.contains("system") || lower.contains("wudf") {
        Color32::from_rgb(92, 110, 130)
    } else if lower.contains("powershell") || lower.contains("cmd") || lower.contains("terminal") {
        Color32::from_rgb(18, 120, 210)
    } else if lower.contains("edge") || lower.contains("chrome") || lower.contains("firefox") {
        Color32::from_rgb(38, 162, 105)
    } else if lower.contains("argus") {
        Color32::from_rgb(76, 194, 255)
    } else {
        let hash = name
            .bytes()
            .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
        let palette = [
            Color32::from_rgb(76, 160, 224),
            Color32::from_rgb(142, 116, 220),
            Color32::from_rgb(66, 180, 132),
            Color32::from_rgb(220, 148, 60),
            Color32::from_rgb(214, 98, 138),
            Color32::from_rgb(68, 178, 178),
        ];
        palette[(hash as usize) % palette.len()]
    };
    ui.painter().rect_filled(rect, 4.0, color.gamma_multiply(0.22));
    ui.painter().rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, color.gamma_multiply(0.55)),
        egui::StrokeKind::Inside,
    );
    let ch = name.chars().next().unwrap_or('?').to_ascii_uppercase();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        ch,
        egui::FontId::proportional(size * 0.56),
        color,
    );
}

#[cfg(windows)]
fn extract_exe_icon(ctx: &Context, exe_path: &str) -> Option<TextureHandle> {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows_sys::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGetFileInfoW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = OsStr::new(exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut shfi: SHFILEINFOW = zeroed();
        let ok = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        );
        if ok == 0 || shfi.hIcon.is_null() {
            return None;
        }
        let hicon = shfi.hIcon;

        let mut info: ICONINFO = zeroed();
        let got_info = GetIconInfo(hicon, &mut info);
        if got_info == 0 {
            DestroyIcon(hicon);
            return None;
        }

        let result = (|| -> Option<TextureHandle> {
            let hbmp = if !info.hbmColor.is_null() {
                info.hbmColor
            } else {
                return None;
            };
            let mut bm: BITMAP = zeroed();
            if GetObjectW(hbmp, size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 {
                return None;
            }
            let w = bm.bmWidth.max(0) as usize;
            let h = bm.bmHeight.max(0) as usize;
            if w == 0 || h == 0 || w > 64 || h > 64 {
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [zeroed()],
            };

            let mut bgra = vec![0u8; w * h * 4];
            let hdc = GetDC(std::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let lines = GetDIBits(
                hdc,
                hbmp,
                0,
                h as u32,
                bgra.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            ReleaseDC(std::ptr::null_mut(), hdc);
            if lines == 0 {
                return None;
            }

            // Convert BGRA -> RGBA in place and ensure opaque icons without alpha still show.
            let mut any_alpha = false;
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
                if px[3] != 0 {
                    any_alpha = true;
                }
            }
            if !any_alpha {
                for px in bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }

            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &bgra);
            Some(ctx.load_texture(format!("ico:{exe_path}"), img, egui::TextureOptions::LINEAR))
        })();

        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        DestroyIcon(hicon);
        result
    }
}

#[cfg(not(windows))]
fn extract_exe_icon(_ctx: &Context, _exe_path: &str) -> Option<TextureHandle> {
    None
}
