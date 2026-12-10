pub fn window_title(title: &str, app_id: &str) -> String {
    [title, app_id, "Unnamed application"]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or_default()
        .to_string()
}
