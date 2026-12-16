use super::{content_fit, paintable};
use crate::settings::WallpaperMode;

#[test]
fn each_wallpaper_mode_maps_to_a_gtk_content_fit() {
    assert_eq!(content_fit(WallpaperMode::Zoom), "cover");
    assert_eq!(content_fit(WallpaperMode::Spanned), "cover");
    assert_eq!(content_fit(WallpaperMode::Stretched), "fill");
    assert_eq!(content_fit(WallpaperMode::Scaled), "contain");
    assert_eq!(content_fit(WallpaperMode::Centered), "scale-down");
    assert_eq!(content_fit(WallpaperMode::Mosaic), "fill");
}

#[test]
fn mosaic_tiles_the_image_and_no_picture_clears_it() {
    assert_eq!(paintable("/a.png", WallpaperMode::Zoom), "/a.png");
    assert_eq!(paintable("/a.png", WallpaperMode::Mosaic), "tile:/a.png");
    assert_eq!(paintable("", WallpaperMode::Mosaic), "");
    assert_eq!(paintable("/a.png", WallpaperMode::None), "");
}
