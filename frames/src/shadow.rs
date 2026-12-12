pub const CORNER: i32 = 48;
pub const MARGIN: i32 = 96;
pub const BOX: i32 = CORNER * 2 + 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CroppedShadow {
    pub width_px: i32,
    pub height_px: i32,
    pub insets: [i32; 4],
    pub pixels: Vec<u8>,
}

fn alpha(data: &[u8], stride: usize, x: usize, y: usize) -> u8 {
    let start = y * stride + x * 4;
    let pixel = u32::from_ne_bytes([data[start], data[start + 1], data[start + 2], data[start + 3]]);
    (pixel >> 24) as u8
}

pub fn crop(data: &[u8], stride: usize, scale: i32) -> CroppedShadow {
    let scale = scale.max(1);
    let full = (BOX + MARGIN * 2) * scale;
    let size = full as usize;
    let mut min_x = size;
    let mut min_y = size;
    let mut max_x = 0;
    let mut max_y = 0;
    for y in 0..size {
        for x in 0..size {
            if alpha(data, stride, x, y) != 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + 1);
                max_y = max_y.max(y + 1);
            }
        }
    }
    let inner_start = (MARGIN * scale) as usize;
    let inner_end = ((MARGIN + BOX) * scale) as usize;
    let logical_reach = |pixels: usize| (pixels as i32 + scale - 1) / scale;
    let insets = if min_x >= max_x {
        [0; 4]
    } else {
        [
            logical_reach(inner_start.saturating_sub(min_x)),
            logical_reach(inner_start.saturating_sub(min_y)),
            logical_reach(max_x.saturating_sub(inner_end)),
            logical_reach(max_y.saturating_sub(inner_end)),
        ]
    };
    let [left, top, right, bottom] = insets;
    let x0 = ((MARGIN - left) * scale) as usize;
    let y0 = ((MARGIN - top) * scale) as usize;
    let width_px = (left + BOX + right) * scale;
    let height_px = (top + BOX + bottom) * scale;
    let row = width_px as usize * 4;
    let mut pixels = Vec::with_capacity(row * height_px as usize);
    for y in y0..y0 + height_px as usize {
        let start = y * stride + x0 * 4;
        pixels.extend_from_slice(&data[start..start + row]);
    }
    CroppedShadow {
        width_px,
        height_px,
        insets,
        pixels,
    }
}

#[cfg(test)]
#[path = "../tests/shadow.rs"]
mod tests;
