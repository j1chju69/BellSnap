//! 앱 아이콘(`assets/chalkak.ico`)을 실행 파일에 내장하고 트레이·창 아이콘으로 변환한다.

use anyhow::{Context, Result, bail};
use image::ImageFormat;

const ICO_BYTES: &[u8] = include_bytes!("../assets/chalkak.ico");
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// 시스템 트레이 아이콘(32px 우선).
pub fn tray_icon() -> Result<tray_icon::Icon> {
    let (rgba, width, height) = decode_frame(32)?;
    tray_icon::Icon::from_rgba(rgba, width, height)
        .context("트레이 아이콘 이미지를 만들지 못했습니다")
}

/// 창 제목 표시줄 / Alt+Tab용 작은 아이콘(32px 우선).
pub fn window_icon() -> Result<winit::window::Icon> {
    let (rgba, width, height) = decode_frame(32)?;
    winit::window::Icon::from_rgba(rgba, width, height)
        .context("창 아이콘 이미지를 만들지 못했습니다")
}

/// 작업 표시줄용 큰 아이콘(64px 우선).
pub fn taskbar_icon() -> Result<winit::window::Icon> {
    let (rgba, width, height) = decode_frame(64)?;
    winit::window::Icon::from_rgba(rgba, width, height)
        .context("작업 표시줄 아이콘 이미지를 만들지 못했습니다")
}

/// 내장된 `.ico`에서 `preferred_size`에 가장 알맞은 프레임을 RGBA8 픽셀로 꺼낸다.
///
/// 정확히 같은 크기가 있으면 그것을 쓰고, 없으면 `preferred_size` 이상 중 가장 작은 크기,
/// 그것도 없으면 가장 큰 크기를 선택한다.
pub fn decode_frame(preferred_size: u32) -> Result<(Vec<u8>, u32, u32)> {
    if ICO_BYTES.len() < 6 {
        bail!("아이콘 데이터가 너무 짧습니다");
    }
    let reserved = read_u16(ICO_BYTES, 0);
    let ico_type = read_u16(ICO_BYTES, 2);
    let count = read_u16(ICO_BYTES, 4) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 {
        bail!("올바르지 않은 ICO 형식입니다");
    }
    if ICO_BYTES.len() < 6 + count * 16 {
        bail!("ICO 디렉터리가 손상되었습니다");
    }

    let mut chosen: Option<(u32, usize, usize)> = None; // (size, offset, len)
    for i in 0..count {
        let entry = &ICO_BYTES[6 + i * 16..6 + (i + 1) * 16];
        let w = if entry[0] == 0 { 256u32 } else { entry[0] as u32 };
        let h = if entry[1] == 0 { 256u32 } else { entry[1] as u32 };
        let size = w.max(h);
        let len = read_u32(entry, 8) as usize;
        let offset = read_u32(entry, 12) as usize;
        if offset + len > ICO_BYTES.len() {
            bail!("ICO 프레임 {i} 범위가 올바르지 않습니다");
        }
        chosen = match chosen {
            None => Some((size, offset, len)),
            Some((best_size, _, _)) => {
                if is_better_size(size, best_size, preferred_size) {
                    Some((size, offset, len))
                } else {
                    chosen
                }
            }
        };
    }

    let (_, offset, len) = chosen.context("ICO에 이미지가 없습니다")?;
    let payload = &ICO_BYTES[offset..offset + len];

    if payload.starts_with(PNG_MAGIC) {
        let img = image::load_from_memory_with_format(payload, ImageFormat::Png)
            .context("ICO 내 PNG 프레임을 읽지 못했습니다")?
            .to_rgba8();
        let (width, height) = img.dimensions();
        return Ok((img.into_raw(), width, height));
    }

    decode_bmp_dib(payload)
}

fn is_better_size(candidate: u32, current: u32, preferred: u32) -> bool {
    if candidate == preferred {
        return true;
    }
    if current == preferred {
        return false;
    }
    let cand_ge = candidate >= preferred;
    let curr_ge = current >= preferred;
    match (cand_ge, curr_ge) {
        (true, false) => true,
        (false, true) => false,
        (true, true) => candidate < current,
        (false, false) => candidate > current,
    }
}

/// 32비트 BGRA `BITMAPINFOHEADER` DIB 프레임을 RGBA8(top-down)로 디코드한다.
fn decode_bmp_dib(data: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    if data.len() < 40 {
        bail!("ICO BMP 헤더가 너무 짧습니다");
    }
    let header_size = read_u32(data, 0) as usize;
    if header_size < 40 || header_size > data.len() {
        bail!("지원하지 않는 ICO BMP 헤더 크기: {header_size}");
    }
    let width = read_i32(data, 4);
    let raw_height = read_i32(data, 8);
    let bit_count = read_u16(data, 14);
    let compression = read_u32(data, 16);
    if width <= 0 || raw_height == 0 {
        bail!("ICO BMP 크기가 올바르지 않습니다: {width}x{raw_height}");
    }
    if bit_count != 32 || compression != 0 {
        bail!("지원하지 않는 ICO BMP 형식: {bit_count}bpp, compression={compression}");
    }

    let w = width as u32;
    let bottom_up = raw_height > 0;
    // ICO DIB의 biHeight는 XOR 마스크와 AND 마스크를 합친 높이다.
    let h = (raw_height.unsigned_abs() / 2).max(1);
    let pixel_bytes = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .context("ICO BMP 크기 오버플로")?;
    if data.len() < header_size + pixel_bytes {
        bail!("ICO BMP 픽셀 데이터가 잘렸습니다");
    }

    let src = &data[header_size..header_size + pixel_bytes];
    let stride = w as usize * 4;
    let mut rgba = vec![0u8; pixel_bytes];
    for y in 0..h as usize {
        let src_y = if bottom_up { h as usize - 1 - y } else { y };
        let src_row = &src[src_y * stride..(src_y + 1) * stride];
        let dst_row = &mut rgba[y * stride..(y + 1) * stride];
        for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
            d[0] = s[2]; // R
            d[1] = s[1]; // G
            d[2] = s[0]; // B
            d[3] = s[3]; // A
        }
    }
    Ok((rgba, w, h))
}

fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

fn read_i32(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_all_key_sizes() {
        for expected in [16u32, 32, 64, 256] {
            let (rgba, w, h) = decode_frame(expected).unwrap();
            assert_eq!((w, h), (expected, expected));
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            assert!(
                rgba.chunks_exact(4).any(|p| p[3] > 200),
                "{expected}px frame should have opaque pixels"
            );
            assert!(
                rgba.chunks_exact(4).any(|p| p[3] == 0),
                "{expected}px frame should have transparent rounded corners"
            );
        }
    }

    #[test]
    fn builds_tray_and_window_icons() {
        assert!(tray_icon().is_ok());
        assert!(window_icon().is_ok());
        assert!(taskbar_icon().is_ok());
    }
}
