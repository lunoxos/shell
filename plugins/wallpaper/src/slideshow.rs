use lunox_plugin::glib;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub fn images_in(dir: &Path) -> Vec<String> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(real) = folder.canonicalize() else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.is_file() && gio::content_type_guess(Some(&path), None).0.starts_with("image/") {
                found.push(path);
            }
        }
    }
    found.sort();
    found.into_iter().filter_map(|path| path.into_os_string().into_string().ok()).collect()
}

pub fn next(current: Option<usize>, count: usize, random: bool, pick: impl FnOnce(usize) -> usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    if !random {
        return Some(current.map_or(0, |index| (index + 1) % count));
    }
    let Some(current) = current.filter(|_| count > 1) else {
        return Some(pick(count));
    };
    let picked = pick(count - 1);
    Some(if picked >= current { picked + 1 } else { picked })
}

pub fn random_below(count: usize) -> usize {
    glib::random_int_range(0, count.min(i32::MAX as usize) as i32) as usize
}

#[cfg(test)]
#[path = "../tests/slideshow.rs"]
mod tests;
