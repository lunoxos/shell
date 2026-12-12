use super::{BOX, MARGIN, crop};

fn canvas(scale: i32, opaque: &[(i32, i32)]) -> (Vec<u8>, usize) {
    let size = ((BOX + MARGIN * 2) * scale) as usize;
    let stride = size * 4;
    let mut data = vec![0u8; stride * size];
    for (x, y) in opaque {
        let start = *y as usize * stride + *x as usize * 4;
        data[start..start + 4].copy_from_slice(&0x8000_0000u32.to_ne_bytes());
    }
    (data, stride)
}

#[test]
fn the_shadow_is_cropped_to_how_far_it_reaches_past_each_side_of_the_window() {
    let (data, stride) = canvas(1, &[(MARGIN - 10, MARGIN + 5), (MARGIN + BOX + 3, MARGIN + BOX + 20)]);
    let cropped = crop(&data, stride, 1);
    assert_eq!(cropped.insets, [10, 0, 4, 21]);
    assert_eq!(cropped.width_px, 10 + BOX + 4);
    assert_eq!(cropped.height_px, BOX + 21);
    assert_eq!(cropped.pixels.len(), (cropped.width_px * cropped.height_px * 4) as usize);
    let first = (5 * cropped.width_px as usize) * 4;
    assert_eq!(cropped.pixels[first..first + 4], 0x8000_0000u32.to_ne_bytes());
}

#[test]
fn on_hidpi_screens_a_partial_logical_pixel_of_shadow_is_kept_whole() {
    let (data, stride) = canvas(2, &[(MARGIN * 2 - 3, MARGIN * 2)]);
    let cropped = crop(&data, stride, 2);
    assert_eq!(cropped.insets, [2, 0, 0, 0]);
    assert_eq!(cropped.width_px, (2 + BOX) * 2);
}

#[test]
fn a_theme_without_window_shadows_gives_an_empty_shadow() {
    let (data, stride) = canvas(1, &[]);
    let cropped = crop(&data, stride, 1);
    assert_eq!(cropped.insets, [0; 4]);
    assert!(cropped.pixels.iter().all(|byte| *byte == 0));
}
