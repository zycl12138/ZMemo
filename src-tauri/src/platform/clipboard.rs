//! On-demand native OS clipboard reader (ZERO background polling threads or timers).
//!
//! Reads the system clipboard only when explicitly invoked by the user's global shortcut or command:
//! - macOS: `NSPasteboard` (`public.utf8-plain-text` -> `public.png` -> `public.tiff` converted to PNG via `NSBitmapImageRep`).
//! - Windows: Win32 `OpenClipboard`/`GetClipboardData` with RAII `CloseClipboard` + `GlobalUnlock`
//!   guards (`CF_UNICODETEXT` -> registered `"PNG"` format -> `CF_DIB` / `CF_DIBV5` encoded to PNG).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Text(String),
    ImagePng(Vec<u8>),
    Empty,
}

#[cfg(any(target_os = "windows", test))]
const MAX_CLIPBOARD_IMAGE_DIM: u32 = 16_384;
#[cfg(any(target_os = "windows", test))]
const MAX_CLIPBOARD_IMAGE_PIXELS: usize = 32_000_000;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Read the current OS clipboard on demand.
///
/// Priority:
/// 1. Non-empty trimmed UTF-8 plain text (`ClipboardContent::Text`)
/// 2. PNG / TIFF / DIB image encoded as PNG bytes (`ClipboardContent::ImagePng`)
/// 3. Otherwise `ClipboardContent::Empty`
pub fn read_system_clipboard() -> Result<ClipboardContent, String> {
    #[cfg(target_os = "macos")]
    {
        read_macos_clipboard()
    }

    #[cfg(target_os = "windows")]
    {
        read_windows_clipboard()
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Ok(ClipboardContent::Empty)
    }
}

#[cfg(target_os = "macos")]
fn read_macos_clipboard() -> Result<ClipboardContent, String> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
        NSPasteboardTypeString, NSPasteboardTypeTIFF,
    };
    use objc2_foundation::NSDictionary;

    autoreleasepool(|_| {
        let pasteboard = NSPasteboard::generalPasteboard();

        // 1. Plain UTF-8 text (prefer when non-empty after trim)
        if let Some(ns_str) = pasteboard.stringForType(unsafe { NSPasteboardTypeString }) {
            let text = ns_str.to_string();
            if !text.trim().is_empty() {
                return Ok(ClipboardContent::Text(text));
            }
        }

        // 2. Direct PNG bytes
        if let Some(ns_data) = pasteboard.dataForType(unsafe { NSPasteboardTypePNG }) {
            if !ns_data.is_empty() {
                let bytes = ns_data.to_vec();
                if bytes.starts_with(PNG_MAGIC) {
                    return Ok(ClipboardContent::ImagePng(bytes));
                }
            }
        }

        // 3. TIFF image (standard macOS screenshot / Preview format) -> encode to PNG via AppKit
        if let Some(ns_data) = pasteboard.dataForType(unsafe { NSPasteboardTypeTIFF }) {
            if !ns_data.is_empty() {
                let Some(rep) = NSBitmapImageRep::imageRepWithData(&ns_data) else {
                    return Err("无法解析剪贴板中的图片数据".to_string());
                };
                let props = NSDictionary::new();
                let Some(png_data) = (unsafe {
                    rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
                }) else {
                    return Err("无法将剪贴板图片转换为 PNG 格式".to_string());
                };
                if !png_data.is_empty() {
                    return Ok(ClipboardContent::ImagePng(png_data.to_vec()));
                }
            }
        }

        Ok(ClipboardContent::Empty)
    })
}

#[cfg(target_os = "windows")]
fn read_windows_clipboard() -> Result<ClipboardContent, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::HGLOBAL;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_DIB: u32 = 8;
    const CF_UNICODETEXT: u32 = 13;
    const CF_DIBV5: u32 = 17;

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: Constructed only after `OpenClipboard` succeeded.
            unsafe {
                CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard {
        handle: HGLOBAL,
        ptr: *const c_void,
    }
    impl GlobalLockGuard {
        unsafe fn lock(handle: HGLOBAL) -> Option<Self> {
            if handle.is_null() {
                return None;
            }
            let ptr = GlobalLock(handle);
            if ptr.is_null() {
                return None;
            }
            Some(Self {
                handle,
                ptr: ptr as *const c_void,
            })
        }
    }
    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            // SAFETY: Constructed only after `GlobalLock` succeeded.
            unsafe {
                GlobalUnlock(self.handle);
            }
        }
    }

    // SAFETY: Passing NULL opens the clipboard associated with the current task.
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return Err("剪贴板正被其他程序占用，请稍后重试".to_string());
    }
    let _clipboard_guard = ClipboardGuard;

    // 1. UTF-16 Unicode plain text
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } != 0 {
        let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
        if let Some(lock) = unsafe { GlobalLockGuard::lock(handle) } {
            let byte_len = unsafe { GlobalSize(handle) };
            let u16_len = byte_len / std::mem::size_of::<u16>();
            if u16_len > 0 {
                // SAFETY: `GlobalLock` returned a valid buffer of at least `byte_len` bytes.
                let slice =
                    unsafe { std::slice::from_raw_parts(lock.ptr as *const u16, u16_len) };
                if let Some(text) = decode_utf16_clipboard_text(slice) {
                    return Ok(ClipboardContent::Text(text));
                }
            }
        }
    }

    // 2. Registered "PNG" clipboard format (Snipping Tool / browsers / modern screenshot apps)
    let png_fmt_name: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
    let png_fmt = unsafe { RegisterClipboardFormatW(png_fmt_name.as_ptr()) };
    if png_fmt != 0 && unsafe { IsClipboardFormatAvailable(png_fmt) } != 0 {
        let handle = unsafe { GetClipboardData(png_fmt) };
        if let Some(lock) = unsafe { GlobalLockGuard::lock(handle) } {
            let byte_len = unsafe { GlobalSize(handle) };
            if byte_len >= PNG_MAGIC.len() {
                // SAFETY: `GlobalLock` returned a valid buffer of at least `byte_len` bytes.
                let bytes =
                    unsafe { std::slice::from_raw_parts(lock.ptr as *const u8, byte_len) };
                if bytes.starts_with(PNG_MAGIC) {
                    return Ok(ClipboardContent::ImagePng(bytes.to_vec()));
                }
            }
        }
    }

    // 3. CF_DIB / CF_DIBV5 bitmap -> encode to PNG
    for fmt in [CF_DIBV5, CF_DIB] {
        if unsafe { IsClipboardFormatAvailable(fmt) } != 0 {
            let handle = unsafe { GetClipboardData(fmt) };
            if let Some(lock) = unsafe { GlobalLockGuard::lock(handle) } {
                let byte_len = unsafe { GlobalSize(handle) };
                if byte_len >= 40 {
                    // SAFETY: `GlobalLock` returned a valid buffer of at least `byte_len` bytes.
                    let dib_bytes =
                        unsafe { std::slice::from_raw_parts(lock.ptr as *const u8, byte_len) };
                    let png_bytes = dib_to_png_bytes(dib_bytes)?;
                    return Ok(ClipboardContent::ImagePng(png_bytes));
                }
            }
        }
    }

    Ok(ClipboardContent::Empty)
}

/// Decode a null-terminated UTF-16 slice (as returned by Windows `CF_UNICODETEXT`),
/// returning `None` if the decoded text is empty or whitespace-only.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn decode_utf16_clipboard_text(raw: &[u16]) -> Option<String> {
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    if end == 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&raw[..end]);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Decode a Windows `CF_DIB` / `CF_DIBV5` buffer (BITMAPINFOHEADER + pixels) and encode it as PNG.
/// Supports 24-bit `BI_RGB`, 32-bit `BI_RGB`, and 32-bit `BI_BITFIELDS` (both bottom-up & top-down).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn dib_to_png_bytes(dib: &[u8]) -> Result<Vec<u8>, String> {
    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;

    if dib.len() < 40 {
        return Err("剪贴板位图数据不完整".to_string());
    }
    let read_u16 = |offset: usize| -> u16 {
        u16::from_le_bytes([dib[offset], dib[offset + 1]])
    };
    let read_u32 = |offset: usize| -> u32 {
        u32::from_le_bytes([
            dib[offset],
            dib[offset + 1],
            dib[offset + 2],
            dib[offset + 3],
        ])
    };
    let read_i32 = |offset: usize| -> i32 {
        i32::from_le_bytes([
            dib[offset],
            dib[offset + 1],
            dib[offset + 2],
            dib[offset + 3],
        ])
    };

    let header_size = read_u32(0) as usize;
    if header_size < 40 || header_size > dib.len() {
        return Err("剪贴板位图头信息无效".to_string());
    }

    let raw_width = read_i32(4);
    let raw_height = read_i32(8);
    let planes = read_u16(12);
    let bit_count = read_u16(14);
    let compression = read_u32(16);
    let clr_used = read_u32(32) as usize;

    if planes != 1 || raw_width <= 0 || raw_height == 0 {
        return Err("不支持的剪贴板位图尺寸".to_string());
    }
    let width = raw_width as u32;
    let height = raw_height.unsigned_abs();
    let top_down = raw_height < 0;

    if width > MAX_CLIPBOARD_IMAGE_DIM
        || height > MAX_CLIPBOARD_IMAGE_DIM
        || (width as usize).saturating_mul(height as usize) > MAX_CLIPBOARD_IMAGE_PIXELS
    {
        return Err("剪贴板图片分辨率过大".to_string());
    }

    let (r_mask, g_mask, b_mask, a_mask, masks_extra_bytes) = if compression == BI_BITFIELDS {
        if header_size == 40 {
            if dib.len() < 52 {
                return Err("剪贴板位图掩码数据不完整".to_string());
            }
            (read_u32(40), read_u32(44), read_u32(48), 0u32, 12usize)
        } else if header_size >= 56 {
            (read_u32(40), read_u32(44), read_u32(48), read_u32(52), 0usize)
        } else if header_size >= 52 {
            (read_u32(40), read_u32(44), read_u32(48), 0u32, 0usize)
        } else {
            return Err("不支持的剪贴板位图格式".to_string());
        }
    } else {
        (0x00FF_0000u32, 0x0000_FF00u32, 0x0000_00FFu32, 0xFF00_0000u32, 0usize)
    };

    let palette_bytes = clr_used.saturating_mul(4);
    let pixel_offset = header_size
        .checked_add(masks_extra_bytes)
        .and_then(|v| v.checked_add(palette_bytes))
        .ok_or_else(|| "剪贴板位图偏移溢出".to_string())?;
    if pixel_offset >= dib.len() {
        return Err("剪贴板位图缺少像素数据".to_string());
    }
    let pixels = &dib[pixel_offset..];

    let (color_type, out_pixels) = match (bit_count, compression) {
        (24, BI_RGB) => {
            let row_bytes = (width as usize)
                .checked_mul(3)
                .ok_or_else(|| "位图行宽溢出".to_string())?;
            let stride = (row_bytes + 3) & !3;
            let needed = stride
                .checked_mul(height as usize)
                .ok_or_else(|| "位图大小溢出".to_string())?;
            if pixels.len() < needed {
                return Err("剪贴板 24 位位图像素数据不完整".to_string());
            }
            let mut rgb = vec![0u8; (width as usize) * (height as usize) * 3];
            for y in 0..(height as usize) {
                let src_y = if top_down { y } else { (height as usize) - 1 - y };
                let src_row = &pixels[src_y * stride..src_y * stride + row_bytes];
                let dst_row = &mut rgb[y * row_bytes..(y + 1) * row_bytes];
                for x in 0..(width as usize) {
                    dst_row[x * 3] = src_row[x * 3 + 2];
                    dst_row[x * 3 + 1] = src_row[x * 3 + 1];
                    dst_row[x * 3 + 2] = src_row[x * 3];
                }
            }
            (png::ColorType::Rgb, rgb)
        }
        (32, BI_RGB) | (32, BI_BITFIELDS) => {
            let stride = (width as usize)
                .checked_mul(4)
                .ok_or_else(|| "位图行宽溢出".to_string())?;
            let needed = stride
                .checked_mul(height as usize)
                .ok_or_else(|| "位图大小溢出".to_string())?;
            if pixels.len() < needed {
                return Err("剪贴板 32 位位图像素数据不完整".to_string());
            }
            let mut rgba = vec![0u8; needed];
            let mut any_nonzero_alpha = false;
            for y in 0..(height as usize) {
                let src_y = if top_down { y } else { (height as usize) - 1 - y };
                let src_row = &pixels[src_y * stride..(src_y + 1) * stride];
                let dst_row = &mut rgba[y * stride..(y + 1) * stride];
                for x in 0..(width as usize) {
                    let px = u32::from_le_bytes([
                        src_row[x * 4],
                        src_row[x * 4 + 1],
                        src_row[x * 4 + 2],
                        src_row[x * 4 + 3],
                    ]);
                    let r = extract_channel(px, r_mask);
                    let g = extract_channel(px, g_mask);
                    let b = extract_channel(px, b_mask);
                    let a = if a_mask != 0 {
                        extract_channel(px, a_mask)
                    } else {
                        255
                    };
                    if a != 0 {
                        any_nonzero_alpha = true;
                    }
                    dst_row[x * 4] = r;
                    dst_row[x * 4 + 1] = g;
                    dst_row[x * 4 + 2] = b;
                    dst_row[x * 4 + 3] = a;
                }
            }
            // Many Windows apps leave alpha=0 in opaque 32-bit DIBs; promote to opaque 255.
            if !any_nonzero_alpha {
                for chunk in rgba.chunks_exact_mut(4) {
                    chunk[3] = 255;
                }
            }
            (png::ColorType::Rgba, rgba)
        }
        _ => {
            return Err(format!(
                "暂不支持的剪贴板位图格式（{bit_count} 位，压缩类型 {compression}）"
            ));
        }
    };

    let mut png_out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_out, width, height);
        encoder.set_color(color_type);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("初始化 PNG 编码器失败：{e}"))?;
        writer
            .write_image_data(&out_pixels)
            .map_err(|e| format!("编码 PNG 图片失败：{e}"))?;
    }
    Ok(png_out)
}

#[cfg(any(target_os = "windows", test))]
fn extract_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    let val = (pixel & mask) >> shift;
    if max_val == 255 {
        val as u8
    } else if max_val == 0 {
        0
    } else {
        ((val as u64 * 255 + (max_val as u64 / 2)) / max_val as u64).min(255) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_clipboard_decoder_handles_null_termination_whitespace_and_unicode() {
        let hello: Vec<u16> = "你好 ZMemo 🚀\0trailing".encode_utf16().collect();
        assert_eq!(
            decode_utf16_clipboard_text(&hello).as_deref(),
            Some("你好 ZMemo 🚀")
        );

        let spaces: Vec<u16> = "   \r\n\t \0".encode_utf16().collect();
        assert_eq!(decode_utf16_clipboard_text(&spaces), None);
        assert_eq!(decode_utf16_clipboard_text(&[0]), None);
        assert_eq!(decode_utf16_clipboard_text(&[]), None);
    }

    fn build_dib_header(
        header_size: u32,
        width: i32,
        height: i32,
        bit_count: u16,
        compression: u32,
    ) -> Vec<u8> {
        let mut buf = vec![0u8; header_size as usize];
        buf[0..4].copy_from_slice(&header_size.to_le_bytes());
        buf[4..8].copy_from_slice(&width.to_le_bytes());
        buf[8..12].copy_from_slice(&height.to_le_bytes());
        buf[12..14].copy_from_slice(&1u16.to_le_bytes()); // planes
        buf[14..16].copy_from_slice(&bit_count.to_le_bytes());
        buf[16..20].copy_from_slice(&compression.to_le_bytes());
        buf
    }

    #[test]
    fn dib_24bit_bottom_up_encodes_valid_png_with_expected_pixels() {
        // 2x2 bottom-up 24-bit DIB:
        // Bottom row (y=1): [Blue, Green] + 2 padding bytes (stride=8)
        // Top row (y=0):    [Red, White]  + 2 padding bytes
        let mut dib = build_dib_header(40, 2, 2, 24, 0);
        // Bottom row in BGR: (255,0,0)=Blue, (0,255,0)=Green, pad 0,0
        dib.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
        // Top row in BGR: (0,0,255)=Red, (255,255,255)=White, pad 0,0
        dib.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);

        let png_bytes = dib_to_png_bytes(&dib).expect("encode 24-bit DIB to PNG");
        assert!(png_bytes.starts_with(PNG_MAGIC));

        let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
        let mut reader = decoder.read_info().expect("read png header");
        let mut out = vec![0u8; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut out).expect("decode png frame");
        assert_eq!(info.width, 2);
        assert_eq!(info.height, 2);
        // Expected RGB top-to-bottom: Red, White, Blue, Green
        assert_eq!(
            &out[..info.buffer_size()],
            &[255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 255, 0]
        );
    }

    #[test]
    fn dib_32bit_top_down_all_zero_alpha_promotes_to_opaque_png() {
        let mut dib = build_dib_header(40, 1, -2, 32, 0);
        // Top row (y=0): BGRA = (10, 20, 30, 0) -> RGB=(30, 20, 10), promoted A=255
        dib.extend_from_slice(&[10, 20, 30, 0]);
        // Bottom row (y=1): BGRA = (40, 50, 60, 0) -> RGB=(60, 50, 40), promoted A=255
        dib.extend_from_slice(&[40, 50, 60, 0]);

        let png_bytes = dib_to_png_bytes(&dib).expect("encode 32-bit DIB to PNG");
        let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
        let mut reader = decoder.read_info().expect("read png header");
        let mut out = vec![0u8; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut out).expect("decode png frame");
        assert_eq!(
            &out[..info.buffer_size()],
            &[30, 20, 10, 255, 60, 50, 40, 255]
        );
    }

    #[test]
    fn dib_decoder_rejects_malformed_or_truncated_buffers() {
        assert!(dib_to_png_bytes(&[0u8; 12]).is_err());
        let bad_dims = build_dib_header(40, 0, 10, 32, 0);
        assert!(dib_to_png_bytes(&bad_dims).is_err());
        let truncated = build_dib_header(40, 4, 4, 24, 0);
        assert!(dib_to_png_bytes(&truncated).is_err());
    }
}
