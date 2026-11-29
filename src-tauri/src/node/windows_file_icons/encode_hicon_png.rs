use std::mem::size_of;

use windows::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW, HGDIOBJ,
    },
    UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO},
};

pub(super) fn encode_hicon_png(icon: HICON) -> Result<Vec<u8>, String> {
    unsafe {
        let mut icon_info = ICONINFO::default();
        GetIconInfo(icon, &mut icon_info)
            .map_err(|error| format!("Could not inspect icon handle: {error}"))?;
        let bitmap_handle = icon_info.hbmColor;
        if bitmap_handle.0.is_null() {
            if !icon_info.hbmMask.0.is_null() {
                let _ = DeleteObject(icon_info.hbmMask.into());
            }
            return Err("Icon does not contain a color bitmap".to_string());
        }

        let mut bitmap = BITMAP::default();
        let object_size = GetObjectW(
            HGDIOBJ(bitmap_handle.0),
            size_of::<BITMAP>() as i32,
            Some((&mut bitmap as *mut BITMAP).cast()),
        );
        if object_size == 0 || bitmap.bmWidth <= 0 || bitmap.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(bitmap_handle.0));
            if !icon_info.hbmMask.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
            }
            return Err("Icon bitmap has invalid dimensions".to_string());
        }

        let width = bitmap.bmWidth as u32;
        let height = bitmap.bmHeight as u32;
        let byte_count = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| {
                let _ = DeleteObject(HGDIOBJ(bitmap_handle.0));
                if !icon_info.hbmMask.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
                }
                "Icon bitmap dimensions are too large".to_string()
            })?;
        let mut pixels = vec![0_u8; byte_count];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bitmap.bmWidth,
                biHeight: -bitmap.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let device_context = CreateCompatibleDC(None);
        if device_context.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap_handle.0));
            if !icon_info.hbmMask.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
            }
            return Err("Could not create a bitmap device context".to_string());
        }
        let read = GetDIBits(
            device_context,
            bitmap_handle,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let has_alpha = pixels.chunks_exact(4).any(|pixel| pixel[3] != 0);
        let mask_pixels = if read != 0 && !has_alpha && !icon_info.hbmMask.0.is_null() {
            let mut mask_pixels = vec![0_u8; byte_count];
            let mut mask_info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bitmap.bmWidth,
                    biHeight: -bitmap.bmHeight,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mask_read = GetDIBits(
                device_context,
                icon_info.hbmMask,
                0,
                height,
                Some(mask_pixels.as_mut_ptr().cast()),
                &mut mask_info,
                DIB_RGB_COLORS,
            );
            (mask_read != 0).then_some(mask_pixels)
        } else {
            None
        };
        let _ = DeleteDC(device_context);
        let _ = DeleteObject(HGDIOBJ(bitmap_handle.0));
        if !icon_info.hbmMask.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
        }
        if read == 0 {
            return Err("Could not read icon bitmap pixels".to_string());
        }

        for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            pixel.swap(0, 2);
            if !has_alpha {
                if let Some(mask_pixels) = &mask_pixels {
                    let mask_pixel = &mask_pixels[index * 4..index * 4 + 3];
                    pixel[3] = if mask_pixel.iter().all(|channel| *channel >= 128) {
                        0
                    } else {
                        255
                    };
                } else {
                    pixel[3] = 255;
                }
            }
        }

        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .and_then(|mut writer| writer.write_image_data(&pixels))
                .map_err(|error| format!("Could not encode icon PNG: {error}"))?;
        }
        Ok(encoded)
    }
}
