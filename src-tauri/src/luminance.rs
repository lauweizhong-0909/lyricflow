use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};

#[derive(Debug, Clone, Deserialize)]
pub struct LyricRect {
    pub id: serde_json::Value,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeResult {
    pub id: serde_json::Value,
    pub theme: String,
}

pub fn detect_luminance_rects(
    win_x: i32,
    win_y: i32,
    win_w: i32,
    win_h: i32,
    scale_factor: f64,
    rects: Vec<LyricRect>,
) -> serde_json::Value {
    unsafe {
        let screen_dc = GetDC(HWND(std::ptr::null_mut()));
        if screen_dc.0.is_null() {
            return serde_json::json!({ "theme": "dark", "lines": Vec::<ThemeResult>::new() });
        }

        // Clamp capture bounds directly to the overlay's desktop window footprint
        let capture_x = win_x.max(0);
        let capture_y = win_y.max(0);
        let capture_w = ((win_w as f64 * scale_factor) as i32).max(100);
        let capture_h = ((win_h as f64 * scale_factor) as i32).max(80);

        let mem_dc = CreateCompatibleDC(screen_dc);
        let hbmp = CreateCompatibleBitmap(screen_dc, capture_w, capture_h);
        let old_bmp = SelectObject(mem_dc, hbmp);

        // Capture desktop background beneath overlay window
        let _ = BitBlt(mem_dc, 0, 0, capture_w, capture_h, screen_dc, capture_x, capture_y, SRCCOPY);

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: capture_w,
                biHeight: -capture_h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default(); 1],
        };

        let mut buffer: Vec<u8> = vec![0; (capture_w * capture_h * 4) as usize];
        GetDIBits(
            mem_dc,
            hbmp,
            0,
            capture_h as u32,
            Some(buffer.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND(std::ptr::null_mut()), screen_dc);

        let get_pixel = |lx: i32, ly: i32| -> Option<(u64, u64, u64)> {
            if lx >= 0 && lx < capture_w && ly >= 0 && ly < capture_h {
                let idx = ((ly * capture_w + lx) * 4) as usize;
                if idx + 2 < buffer.len() {
                    let b = buffer[idx] as u64;
                    let g = buffer[idx + 1] as u64;
                    let r = buffer[idx + 2] as u64;
                    return Some((r, g, b));
                }
            }
            None
        };

        // 1. Calculate overall window background luminance across center reading zone
        let mut win_r_sum: u64 = 0;
        let mut win_g_sum: u64 = 0;
        let mut win_b_sum: u64 = 0;
        let mut win_count: u64 = 0;

        let start_x = (capture_w as f64 * 0.1) as i32;
        let end_x = (capture_w as f64 * 0.9) as i32;
        let start_y = (capture_h as f64 * 0.15) as i32;
        let end_y = (capture_h as f64 * 0.85) as i32;
        let step_x = ((end_x - start_x) / 16).max(1);
        let step_y = ((end_y - start_y) / 8).max(1);

        for px in (start_x..end_x).step_by(step_x as usize) {
            for py in (start_y..end_y).step_by(step_y as usize) {
                if let Some((r, g, b)) = get_pixel(px, py) {
                    win_r_sum += r;
                    win_g_sum += g;
                    win_b_sum += b;
                    win_count += 1;
                }
            }
        }

        let window_theme = if win_count > 0 {
            let r_avg = (win_r_sum / win_count) as f64;
            let g_avg = (win_g_sum / win_count) as f64;
            let b_avg = (win_b_sum / win_count) as f64;
            let lum = 0.299 * r_avg + 0.587 * g_avg + 0.114 * b_avg;
            if lum > 128.0 {
                "light".to_string()
            } else {
                "dark".to_string()
            }
        } else {
            "dark".to_string()
        };

        // 2. Sample visible lines
        let mut line_results = Vec::new();
        for r in rects {
            let local_rx = (r.x * scale_factor) as i32;
            let local_ry = (r.y * scale_factor) as i32;
            let local_rw = (r.width * scale_factor) as i32;
            let local_rh = (r.height * scale_factor) as i32;

            if local_ry + local_rh < 0 || local_ry >= capture_h {
                // Off-screen line -> inherits window theme
                line_results.push(ThemeResult { id: r.id, theme: window_theme.clone() });
                continue;
            }

            let offset_y = (local_rh as f32 * 0.25).max(4.0) as i32;
            let offset_x = (local_rw as f32 * 0.08).max(6.0) as i32;

            let top_y = local_ry - offset_y;
            let bot_y = local_ry + local_rh + offset_y;
            let left_x = local_rx - offset_x;
            let right_x = local_rx + local_rw + offset_x;

            let mut r_sum: u64 = 0;
            let mut g_sum: u64 = 0;
            let mut b_sum: u64 = 0;
            let mut count: u64 = 0;

            let s_step_x = (local_rw / 8).max(1);
            for px in (local_rx..(local_rx + local_rw)).step_by(s_step_x as usize) {
                for py in [top_y, bot_y] {
                    if let Some((r, g, b)) = get_pixel(px, py) {
                        r_sum += r;
                        g_sum += g;
                        b_sum += b;
                        count += 1;
                    }
                }
            }

            let s_step_y = (local_rh / 3).max(1);
            for py in (local_ry..(local_ry + local_rh)).step_by(s_step_y as usize) {
                for px in [left_x, right_x] {
                    if let Some((r, g, b)) = get_pixel(px, py) {
                        r_sum += r;
                        g_sum += g;
                        b_sum += b;
                        count += 1;
                    }
                }
            }

            let theme = if count > 0 {
                let r_avg = (r_sum / count) as f64;
                let g_avg = (g_sum / count) as f64;
                let b_avg = (b_sum / count) as f64;
                let lum = 0.299 * r_avg + 0.587 * g_avg + 0.114 * b_avg;
                if lum > 128.0 {
                    "light".to_string()
                } else {
                    "dark".to_string()
                }
            } else {
                window_theme.clone()
            };

            line_results.push(ThemeResult { id: r.id, theme });
        }

        serde_json::json!({
            "theme": window_theme,
            "lines": line_results
        })
    }
}
