use core::ffi::c_void;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    GdiFlush, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, FF_SWISS, HBITMAP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{SetLayeredWindowAttributes, LWA_ALPHA};

#[derive(Clone, Copy)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn from_bgr_u32(bgr: u32, a: u8) -> Self {
        Self {
            r: (bgr & 0xFF) as u8,
            g: ((bgr >> 8) & 0xFF) as u8,
            b: ((bgr >> 16) & 0xFF) as u8,
            a,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

pub fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enables native Windows 11 rounded corners, soft elevation drop shadow, dark immersive chrome,
/// and GPU-accelerated Acrylic frosted backdrop blur dynamically (zero static dwmapi.dll import).
/// Falls back gracefully to sleek layered translucency on Windows 10.
pub fn enable_win11_glass(hwnd: HWND, alpha: u8) {
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);

        let dll = wide_z("dwmapi.dll");
        if let Ok(hmod) = LoadLibraryW(PCWSTR(dll.as_ptr())) {
            let sym = b"DwmSetWindowAttribute\0";
            if let Some(proc_fn) = GetProcAddress(hmod, PCSTR(sym.as_ptr())) {
                type DwmSetAttrFn = unsafe extern "system" fn(
                    HWND,
                    u32,
                    *const c_void,
                    u32,
                ) -> i32;
                let set_attr: DwmSetAttrFn = core::mem::transmute(proc_fn);

                // DWMWA_USE_IMMERSIVE_DARK_MODE (20) = TRUE
                let dark: u32 = 1;
                let _ = set_attr(hwnd, 20, &dark as *const u32 as *const c_void, 4);

                // DWMWA_WINDOW_CORNER_PREFERENCE (33) = DWMWCP_ROUND (2)
                let round: u32 = 2;
                let _ = set_attr(hwnd, 33, &round as *const u32 as *const c_void, 4);

                // DWMWA_SYSTEMBACKDROP_TYPE (38) = DWMSBT_TRANSIENTWINDOW (3 = Acrylic)
                let acrylic: u32 = 3;
                let _ = set_attr(hwnd, 38, &acrylic as *const u32 as *const c_void, 4);
            }
        }
    }
}

/// Fast, zero-flicker, analytic sub-pixel anti-aliased 2D canvas backed by a 32-bit Win32 DIBSection.
/// Eliminates all jagged GDI RoundRect/Ellipse artifacts while supporting ClearType Segoe UI text.
pub struct GlassCanvas {
    mem_dc: HDC,
    dib: HBITMAP,
    old_bmp: HGDIOBJ,
    pixels: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl GlassCanvas {
    pub fn new(target_hdc: HDC, w: i32, h: i32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mem_dc = CreateCompatibleDC(target_hdc);
            if mem_dc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = core::ptr::null_mut();
            let dib = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) if !b.is_invalid() && !bits.is_null() => b,
                _ => {
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
            };
            let old_bmp = SelectObject(mem_dc, dib);
            Some(Self {
                mem_dc,
                dib,
                old_bmp,
                pixels: bits as *mut u32,
                w,
                h,
            })
        }
    }

    #[inline]
    fn buf_mut(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(self.pixels, (self.w * self.h) as usize) }
    }

    #[inline]
    fn blend_pixel(dst: u32, src: Rgba, cov: f32) -> u32 {
        let a = (src.a as f32 / 255.0) * cov;
        if a <= 0.001 {
            return dst;
        }
        if a >= 0.999 {
            return (0xFFu32 << 24)
                | ((src.r as u32) << 16)
                | ((src.g as u32) << 8)
                | (src.b as u32);
        }
        let inv = 1.0 - a;
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let r = (src.r as f32 * a + dr * inv).round().clamp(0.0, 255.0) as u32;
        let g = (src.g as f32 * a + dg * inv).round().clamp(0.0, 255.0) as u32;
        let b = (src.b as f32 * a + db * inv).round().clamp(0.0, 255.0) as u32;
        (0xFFu32 << 24) | (r << 16) | (g << 8) | b
    }

    #[inline]
    fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        Rgba {
            r: (a.r as f32 + (b.r as f32 - a.r as f32) * t).round() as u8,
            g: (a.g as f32 + (b.g as f32 - a.g as f32) * t).round() as u8,
            b: (a.b as f32 + (b.b as f32 - a.b as f32) * t).round() as u8,
            a: (a.a as f32 + (b.a as f32 - a.a as f32) * t).round() as u8,
        }
    }

    #[inline]
    fn sdf_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hx - r);
        let qy = (py - cy).abs() - (hy - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }

    pub fn fill_vertical_gradient(&mut self, top: Rgba, bot: Rgba) {
        let w = self.w;
        let h = self.h;
        let denom = (h - 1).max(1) as f32;
        let buf = self.buf_mut();
        for y in 0..h {
            let c = Self::lerp_rgba(top, bot, y as f32 / denom);
            let px = (0xFFu32 << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
            let row = (y * w) as usize;
            buf[row..row + w as usize].fill(px);
        }
    }

    pub fn fill_radial_glow(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if radius <= 1.0 || color.a == 0 {
            return;
        }
        let w = self.w;
        let h = self.h;
        let x0 = (cx - radius).floor().max(0.0) as i32;
        let x1 = (cx + radius).ceil().min((w - 1) as f32) as i32;
        let y0 = (cy - radius).floor().max(0.0) as i32;
        let y1 = (cy + radius).ceil().min((h - 1) as f32) as i32;
        let inv_r = 1.0 / radius;
        let buf = self.buf_mut();
        for y in y0..=y1 {
            let dy = (y as f32 + 0.5) - cy;
            let row = (y * w) as usize;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5) - cx;
                let t = ((dx * dx + dy * dy).sqrt() * inv_r).min(1.0);
                if t < 1.0 {
                    // Smooth cubic falloff for authentic atmospheric Apple glow
                    let falloff = (1.0 - t) * (1.0 - t);
                    let idx = row + x as usize;
                    buf[idx] = Self::blend_pixel(buf[idx], color, falloff);
                }
            }
        }
    }

    pub fn fill_rounded_rect(&mut self, x: f32, y: f32, rw: f32, rh: f32, r: f32, color: Rgba) {
        self.fill_rounded_rect_grad(x, y, rw, rh, r, color, color);
    }

    pub fn fill_rounded_rect_grad(
        &mut self,
        x: f32,
        y: f32,
        rw: f32,
        rh: f32,
        r: f32,
        top: Rgba,
        bot: Rgba,
    ) {
        if rw <= 0.0 || rh <= 0.0 {
            return;
        }
        let r = r.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let cx = x + rw * 0.5;
        let cy = y + rh * 0.5;
        let hx = rw * 0.5;
        let hy = rh * 0.5;
        let w = self.w;
        let h = self.h;
        let x0 = (x - 1.5).floor().max(0.0) as i32;
        let x1 = (x + rw + 1.5).ceil().min((w - 1) as f32) as i32;
        let y0 = (y - 1.5).floor().max(0.0) as i32;
        let y1 = (y + rh + 1.5).ceil().min((h - 1) as f32) as i32;
        let buf = self.buf_mut();

        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            let t = ((fy - y) / rh).clamp(0.0, 1.0);
            let col = Self::lerp_rgba(top, bot, t);
            let row = (py * w) as usize;
            for px in x0..=x1 {
                let d = Self::sdf_rounded_rect(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
                if d < 0.65 {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    let idx = row + px as usize;
                    buf[idx] = Self::blend_pixel(buf[idx], col, cov);
                }
            }
        }
    }

    pub fn stroke_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        rw: f32,
        rh: f32,
        r: f32,
        thickness: f32,
        color: Rgba,
    ) {
        if rw <= 0.0 || rh <= 0.0 || thickness <= 0.0 {
            return;
        }
        let r = r.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let cx = x + rw * 0.5;
        let cy = y + rh * 0.5;
        let hx = rw * 0.5;
        let hy = rh * 0.5;
        let half_t = thickness * 0.5;
        let w = self.w;
        let h = self.h;
        let x0 = (x - half_t - 1.5).floor().max(0.0) as i32;
        let x1 = (x + rw + half_t + 1.5).ceil().min((w - 1) as f32) as i32;
        let y0 = (y - half_t - 1.5).floor().max(0.0) as i32;
        let y1 = (y + rh + half_t + 1.5).ceil().min((h - 1) as f32) as i32;
        let buf = self.buf_mut();

        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            let row = (py * w) as usize;
            for px in x0..=x1 {
                let d = Self::sdf_rounded_rect(px as f32 + 0.5, fy, cx, cy, hx, hy, r);
                let dist_ring = d.abs() - half_t;
                if dist_ring < 0.65 {
                    let cov = (0.5 - dist_ring).clamp(0.0, 1.0);
                    let idx = row + px as usize;
                    buf[idx] = Self::blend_pixel(buf[idx], color, cov);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgba) {
        if r <= 0.0 {
            return;
        }
        let w = self.w;
        let h = self.h;
        let x0 = (cx - r - 1.5).floor().max(0.0) as i32;
        let x1 = (cx + r + 1.5).ceil().min((w - 1) as f32) as i32;
        let y0 = (cy - r - 1.5).floor().max(0.0) as i32;
        let y1 = (cy + r + 1.5).ceil().min((h - 1) as f32) as i32;
        let buf = self.buf_mut();
        for py in y0..=y1 {
            let dy = (py as f32 + 0.5) - cy;
            let row = (py * w) as usize;
            for px in x0..=x1 {
                let dx = (px as f32 + 0.5) - cx;
                let d = (dx * dx + dy * dy).sqrt() - r;
                if d < 0.65 {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    let idx = row + px as usize;
                    buf[idx] = Self::blend_pixel(buf[idx], color, cov);
                }
            }
        }
    }

    pub fn draw_hline(&mut self, x0: i32, x1: i32, y: i32, color: Rgba) {
        if y < 0 || y >= self.h {
            return;
        }
        let sx = x0.max(0);
        let ex = x1.min(self.w - 1);
        let row = (y * self.w) as usize;
        let buf = self.buf_mut();
        for x in sx..=ex {
            let idx = row + x as usize;
            buf[idx] = Self::blend_pixel(buf[idx], color, 1.0);
        }
    }

    pub fn draw_text(
        &mut self,
        text: &str,
        rect: RECT,
        font: HFONT,
        color: Rgba,
        flags: DRAW_TEXT_FORMAT,
    ) {
        let mut r = rect;
        let mut wide = wide_z(text);
        let cref = COLORREF(
            ((color.b as u32) << 16) | ((color.g as u32) << 8) | (color.r as u32),
        );
        unsafe {
            let old_f = SelectObject(self.mem_dc, font);
            SetBkMode(self.mem_dc, TRANSPARENT);
            SetTextColor(self.mem_dc, cref);
            DrawTextW(self.mem_dc, &mut wide, &mut r, flags);
            SelectObject(self.mem_dc, old_f);
        }
    }

    pub fn blit_to(&self, target_hdc: HDC) {
        unsafe {
            let _ = GdiFlush();
            let _ = BitBlt(target_hdc, 0, 0, self.w, self.h, self.mem_dc, 0, 0, SRCCOPY);
        }
    }
}

impl Drop for GlassCanvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_bmp);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

pub fn make_ui_font(height: i32, weight: i32) -> HFONT {
    // Segoe UI Variable Text on Windows 11 falls back seamlessly to Segoe UI on Windows 10
    let face = wide_z("Segoe UI Variable Text");
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}
