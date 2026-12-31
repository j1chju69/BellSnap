//! Windows GDI ClearType 기반 선명한 UI 텍스트 렌더러.
//!
//! `softbuffer`에 넘길 32비트 top-down `0x00RRGGBB` 버퍼를 `DIBSection`으로 직접 관리하여
//! 배경·카드·이미지는 Rust로 그리고, 글자는 Windows 네이티브 ClearType("맑은 고딕")로 렌더링한다.

use std::collections::HashMap;
use std::slice;

use anyhow::{Result, bail};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_BOLD, FW_MEDIUM,
    FW_NORMAL, FW_SEMIBOLD, GdiFlush, HDC, HFONT, HGDIOBJ, OUT_TT_PRECIS, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};

pub const WEIGHT_NORMAL: i32 = FW_NORMAL as i32;
pub const WEIGHT_MEDIUM: i32 = FW_MEDIUM as i32;
pub const WEIGHT_SEMIBOLD: i32 = FW_SEMIBOLD as i32;
pub const WEIGHT_BOLD: i32 = FW_BOLD as i32;

const DEFAULT_FONT_NAME: &str = "맑은 고딕";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// 32비트 `0x00RRGGBB` top-down DIBSection과 메모리 DC를 묶어 관리하는 UI 캔버스.
pub struct UiCanvas {
    hdc: HDC,
    hbmp: HGDIOBJ,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
    fonts: HashMap<(i32, i32), HFONT>,
}

impl UiCanvas {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        // SAFETY: 화면 호환 메모리 DC 생성. 실패 시 null을 검사한다.
        let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if hdc.is_null() {
            bail!("GDI 메모리 DC를 만들지 못했습니다");
        }
        let (hbmp, bits) = match create_dib(hdc, w, h) {
            Ok(pair) => pair,
            Err(e) => {
                unsafe {
                    DeleteDC(hdc);
                }
                return Err(e);
            }
        };
        // SAFETY: 새로 만든 DIB를 메모리 DC에 선택하고 이전 오브젝트를 보관한다.
        let old_bmp = unsafe { SelectObject(hdc, hbmp) };
        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
        }
        Ok(Self {
            hdc,
            hbmp,
            old_bmp,
            bits,
            width: w,
            height: h,
            fonts: HashMap::new(),
        })
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// 크기가 바뀌었으면 DIBSection을 다시 만든다.
    pub fn resize(&mut self, width: i32, height: i32) -> Result<()> {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return Ok(());
        }
        let (new_hbmp, new_bits) = create_dib(self.hdc, w, h)?;
        // SAFETY: 새 비트맵을 먼저 선택한 뒤 기존 비트맵을 해제한다.
        unsafe {
            SelectObject(self.hdc, new_hbmp);
            DeleteObject(self.hbmp);
        }
        self.hbmp = new_hbmp;
        self.bits = new_bits;
        self.width = w;
        self.height = h;
        Ok(())
    }

    /// 직접 픽셀을 쓰기 전에 GDI 작업을 동기화하고 가변 슬라이스를 돌려준다.
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        // SAFETY: pending GDI draw를 플러시한 뒤 유효한 DIB 버퍼를 슬라이스로 빌린다.
        unsafe {
            GdiFlush();
            slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize)
        }
    }

    /// GDI 작업을 동기화하고 읽기 전용 픽셀 슬라이스를 돌려준다.
    pub fn pixels(&self) -> &[u32] {
        // SAFETY: pending GDI draw를 플러시한 뒤 유효한 DIB 버퍼를 슬라이스로 빌린다.
        unsafe {
            GdiFlush();
            slice::from_raw_parts(self.bits, (self.width * self.height) as usize)
        }
    }

    /// `softbuffer` 버퍼에 완성된 프레임을 복사한다.
    pub fn copy_to(&self, dst: &mut [u32]) {
        let src = self.pixels();
        let len = src.len().min(dst.len());
        dst[..len].copy_from_slice(&src[..len]);
    }

    /// 한 줄 텍스트의 실제 픽셀 너비를 계산한다.
    pub fn measure_text(&mut self, text: &str, px_height: i32, weight: i32) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let font = match self.get_or_create_font(px_height.max(6), weight) {
            Some(f) => f,
            None => return 0,
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: 유효한 DC/폰트/RECT와 UTF-16 슬라이스 길이를 넘긴다.
        unsafe {
            let prev = SelectObject(self.hdc, font);
            DrawTextW(
                self.hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.hdc, prev);
        }
        (rect.right - rect.left).max(0)
    }

    /// ClearType으로 한 줄 텍스트를 지정 사각형 안에 그린다. 너무 길면 말줄임(`...`) 처리한다.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        px_height: i32,
        weight: i32,
        color: [u8; 3],
        align: Align,
    ) {
        if text.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        let Some(font) = self.get_or_create_font(px_height.max(6), weight) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let align_flag = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        let color_ref = color[0] as u32 | ((color[1] as u32) << 8) | ((color[2] as u32) << 16);
        // SAFETY: 유효한 DC/폰트/RECT와 UTF-16 슬라이스 길이를 넘긴다.
        unsafe {
            let prev = SelectObject(self.hdc, font);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, color_ref);
            DrawTextW(
                self.hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align_flag,
            );
            SelectObject(self.hdc, prev);
        }
    }

    fn get_or_create_font(&mut self, px_height: i32, weight: i32) -> Option<HFONT> {
        let key = (px_height, weight);
        if let Some(&font) = self.fonts.get(&key) {
            return Some(font);
        }
        let face: Vec<u16> = DEFAULT_FONT_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: 음수 높이(-px_height)는 정확한 문자 픽셀 높이(em height)를 지정한다.
        let font = unsafe {
            CreateFontW(
                -px_height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH | FF_DONTCARE) as u32,
                face.as_ptr(),
            )
        };
        if font.is_null() {
            return None;
        }
        self.fonts.insert(key, font);
        Some(font)
    }
}

impl Drop for UiCanvas {
    fn drop(&mut self) {
        // SAFETY: 생성한 폰트, DIB 비트맵, 메모리 DC를 순서대로 해제한다.
        unsafe {
            for (_, font) in self.fonts.drain() {
                DeleteObject(font);
            }
            SelectObject(self.hdc, self.old_bmp);
            DeleteObject(self.hbmp);
            DeleteDC(self.hdc);
        }
    }
}

fn create_dib(hdc: HDC, width: i32, height: i32) -> Result<(HGDIOBJ, *mut u32)> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [unsafe { std::mem::zeroed() }],
    };
    let mut raw_bits: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: 유효한 BITMAPINFO와 DC를 넘기며, 반환된 raw_bits는 hbmp가 살아 있는 동안 유효하다.
    let hbmp = unsafe {
        CreateDIBSection(
            hdc,
            &mut info,
            DIB_RGB_COLORS,
            &mut raw_bits,
            std::ptr::null_mut(),
            0,
        )
    };
    if hbmp.is_null() || raw_bits.is_null() {
        bail!("GDI DIBSection을 만들지 못했습니다 ({width}x{height})");
    }
    Ok((hbmp as HGDIOBJ, raw_bits as *mut u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_cleartype_text_and_measures_width() {
        let mut canvas = UiCanvas::new(320, 64).unwrap();
        canvas.pixels_mut().fill(0x001B_1F27);

        let w = canvas.measure_text("BellSnap 한글 테스트", 16, WEIGHT_SEMIBOLD);
        assert!(w > 40 && w < 320, "unexpected measured width: {w}");

        canvas.draw_text(
            "BellSnap 한글 테스트",
            8,
            8,
            304,
            48,
            16,
            WEIGHT_SEMIBOLD,
            [0xFF, 0xFF, 0xFF],
            Align::Left,
        );

        let changed = canvas.pixels().iter().filter(|&&p| p != 0x001B_1F27).count();
        assert!(changed > 100, "expected ClearType text pixels, got {changed}");

        canvas.resize(200, 48).unwrap();
        assert_eq!((canvas.width(), canvas.height()), (200, 48));
        assert_eq!(canvas.pixels().len(), 200 * 48);
    }
}
