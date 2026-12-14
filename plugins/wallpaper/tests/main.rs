use super::content_fit;
use crate::settings::WallpaperMode;

#[test]
fn each_wallpaper_mode_maps_to_a_gtk_content_fit() {
    assert_eq!(content_fit(WallpaperMode::Center), "scale-down");
    assert_eq!(content_fit(WallpaperMode::Fill), "cover");
    assert_eq!(content_fit(WallpaperMode::Fit), "contain");
    assert_eq!(content_fit(WallpaperMode::Stretch), "fill");
}
