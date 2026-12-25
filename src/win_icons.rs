//! Zero-dependency native Windows executable icon extractor with multi-stage fallback
//! and bounded LRU-style cache. Extracts real small (16x16 / 20x20) app icons via
//! `SHGetFileInfoW`, including System32/SysWOW64 resolution and `SHGFI_USEFILEATTRIBUTES`
//! fallback for protected/system processes.

use egui::{Color32, Context, Stroke, TextureHandle, Ui, Vec2};
use std::collections::HashMap;

const MAX_CACHED_ICONS: usize = 160;
const MAX_EXTRACTS_PER_FRAME: usize = 4;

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

    /// Draw the real native OS icon for `exe_path` / `name`, with multi-stage Windows fallback.
    pub fn draw_icon(
        &mut self,
        ctx: &Context,
        ui: &mut Ui,
        name: &str,
        exe_path: &str,
        size: f32,
    ) {
        let key = if !exe_path.is_empty() {
            exe_path.to_ascii_lowercase()
        } else {
            format!("name:{}", name.to_ascii_lowercase())
        };

        if let Some(entry) = self.textures.get(&key) {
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
            draw_fallback_badge(ui, name, size);
            return;
        }

        if self.extracts_this_frame < MAX_EXTRACTS_PER_FRAME {
            self.extracts_this_frame += 1;
            if self.textures.len() >= MAX_CACHED_ICONS
                && let Some(k) = self.textures.keys().next().cloned()
            {
                self.textures.remove(&k);
            }
            let tex = extract_icon_with_fallback(ctx, name, exe_path);
            let ok = tex.is_some();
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
            ctx.request_repaint();
        }

        draw_fallback_badge(ui, name, size);
    }
}

/// Sleek frosted monochrome icon badge matching `notch-rs` / Windows 11 Task Manager.
fn draw_fallback_badge(ui: &mut Ui, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let bg = Color32::from_rgba_unmultiplied(255, 255, 255, 18);
    let border = Color32::from_rgba_unmultiplied(255, 255, 255, 34);
    let fg = Color32::from_rgb(0xd4, 0xd9, 0xe3);
    ui.painter().rect_filled(rect, 4.0, bg);
    ui.painter()
        .rect_stroke(rect, 4.0, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);

    let lower = name.to_ascii_lowercase();
    if lower == "system"
        || lower == "registry"
        || lower == "memcompression"
        || lower.contains("svchost")
        || lower.contains("host")
        || lower.contains("csrss")
        || lower.contains("services")
        || lower.contains("lsass")
    {
        // Minimal system gear dot inside frosted tile
        ui.painter()
            .circle_stroke(rect.center(), size * 0.24, Stroke::new(1.2_f32, fg));
        ui.painter().circle_filled(rect.center(), 1.4, fg);
    } else {
        let ch = name.chars().next().unwrap_or('?').to_ascii_uppercase();
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            ch,
            egui::FontId::proportional(size * 0.54),
            fg,
        );
    }
}

#[cfg(windows)]
fn extract_icon_with_fallback(ctx: &Context, name: &str, exe_path: &str) -> Option<TextureHandle> {
    // 1. Direct path reported by sysinfo
    if !exe_path.is_empty()
        && let Some(tex) = extract_exe_icon(ctx, exe_path, false)
    {
        return Some(tex);
    }

    // 2. Probe standard Windows system directories when exe_path is empty/restricted
    let lower = name.to_ascii_lowercase();
    let system_candidates = [
        format!(r"C:\Windows\System32\{name}"),
        format!(r"C:\Windows\SysWOW64\{name}"),
        format!(r"C:\Windows\{name}"),
    ];
    for candidate in &system_candidates {
        if std::path::Path::new(candidate).exists()
            && let Some(tex) = extract_exe_icon(ctx, candidate, false)
        {
            return Some(tex);
        }
    }

    // 3. Map pseudo/kernel processes to Windows' real system executable icon
    if lower == "system" || lower == "registry" || lower == "memcompression" || lower == "idle" {
        if let Some(tex) = extract_exe_icon(ctx, r"C:\Windows\System32\ntoskrnl.exe", false) {
            return Some(tex);
        }
    }

    // 4. Generic real Windows executable icon via SHGFI_USEFILEATTRIBUTES (matches Task Manager!)
    let fallback_name = if lower.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    extract_exe_icon(ctx, &fallback_name, true)
}

#[cfg(not(windows))]
fn extract_icon_with_fallback(_ctx: &Context, _name: &str, _exe_path: &str) -> Option<TextureHandle> {
    None
}

#[cfg(windows)]
fn extract_exe_icon(ctx: &Context, exe_path: &str, use_file_attrs: bool) -> Option<TextureHandle> {
    use std::ffi::OsStr;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows_sys::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    let wide: Vec<u16> = OsStr::new(exe_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let (attrs, flags) = if use_file_attrs {
        (
            FILE_ATTRIBUTE_NORMAL,
            SHGFI_ICON | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES,
        )
    } else {
        (0, SHGFI_ICON | SHGFI_SMALLICON)
    };

    unsafe {
        let mut shfi: SHFILEINFOW = zeroed();
        let ok = SHGetFileInfoW(
            wide.as_ptr(),
            attrs,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            flags,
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
                    biHeight: -(h as i32),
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
            let tex_key = if use_file_attrs {
                "ico:generic-exe".to_string()
            } else {
                format!("ico:{}", exe_path.to_ascii_lowercase())
            };
            Some(ctx.load_texture(tex_key, img, egui::TextureOptions::LINEAR))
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
