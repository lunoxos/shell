use super::{images_in, next};

#[test]
fn alphabetical_order_wraps_around() {
    assert_eq!(next(None, 3, false, |_| unreachable!()), Some(0));
    assert_eq!(next(Some(0), 3, false, |_| unreachable!()), Some(1));
    assert_eq!(next(Some(2), 3, false, |_| unreachable!()), Some(0));
    assert_eq!(next(Some(0), 0, false, |_| unreachable!()), None);
}

#[test]
fn random_order_never_repeats_the_current_image() {
    assert_eq!(next(None, 4, true, |count| count - 1), Some(3));
    assert_eq!(next(Some(1), 4, true, |_| 0), Some(0));
    assert_eq!(next(Some(1), 4, true, |_| 1), Some(2));
    assert_eq!(next(Some(3), 4, true, |count| count - 1), Some(2));
    assert_eq!(next(Some(0), 1, true, |_| 0), Some(0));
}

#[test]
fn images_come_from_every_subfolder_sorted() {
    let root = std::env::temp_dir().join(format!("lunox-slideshow-test-{}", std::process::id()));
    std::fs::create_dir_all(root.join("b")).unwrap();
    for file in ["z.png", "notes.txt", "b/a.jpg"] {
        std::fs::write(root.join(file), b"").unwrap();
    }
    std::os::unix::fs::symlink(&root, root.join("b/loop")).unwrap();
    let images = images_in(&root);
    std::fs::remove_dir_all(&root).unwrap();
    let expected: Vec<String> = ["b/a.jpg", "z.png"].iter().map(|file| root.join(file).display().to_string()).collect();
    assert_eq!(images, expected);
}
