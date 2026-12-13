use super::{Request, encode_frame, encode_shadow, take_request};
use crate::options::{Button, Frame};

#[test]
fn a_render_request_carries_the_window_title_byte_for_byte() {
    let title = "Files — Home\tfolder";
    let mut buffer = format!("RENDER 7 800 2 3 close none {}\n{title}", title.len()).into_bytes();
    assert_eq!(
        take_request(&mut buffer),
        Ok(Some(Request::Render {
            id: 7,
            frame: Frame {
                title: title.into(),
                width: 800,
                scale: 2,
                active: true,
                maximized: true,
                tiled: false,
                hovered: Some(Button::Close),
                pressed: None,
            },
        }))
    );
    assert!(buffer.is_empty());
}

#[test]
fn a_request_split_across_reads_waits_for_the_rest_of_the_title() {
    let mut buffer = b"RENDER 1 640 1 0 none none 5\nFil".to_vec();
    assert_eq!(take_request(&mut buffer), Ok(None));
    buffer.extend_from_slice(b"es");
    assert!(matches!(take_request(&mut buffer), Ok(Some(Request::Render { id: 1, .. }))));
}

#[test]
fn several_requests_in_one_read_are_handled_in_order() {
    let mut buffer = b"RENDER 3 100 1 1 none none 1\naRENDER 4 100 1 1 none maximize 1\nb".to_vec();
    assert!(matches!(take_request(&mut buffer), Ok(Some(Request::Render { id: 3, .. }))));
    assert!(matches!(take_request(&mut buffer), Ok(Some(Request::Render { id: 4, .. }))));
    assert_eq!(take_request(&mut buffer), Ok(None));
}

#[test]
fn garbage_and_absurd_requests_are_rejected() {
    assert!(take_request(&mut b"HELLO\n".to_vec()).is_err());
    assert!(take_request(&mut b"RENDER 1 0 1 0 none none 0\n".to_vec()).is_err());
    assert!(take_request(&mut b"RENDER 1 100 9 0 none none 0\n".to_vec()).is_err());
    assert!(take_request(&mut b"RENDER 1 100 1 0 help none 0\n".to_vec()).is_err());
    assert!(take_request(&mut b"RENDER 1 100 1 0 none none 999999\n".to_vec()).is_err());
    assert!(take_request(&mut vec![b'x'; 300]).is_err());
}

#[test]
fn a_frame_reply_lists_where_gtk_placed_each_button_before_the_pixels() {
    let message = encode_frame(9, 1600, 94, 47, &[(Button::Close, [760, 8, 30, 30])], &[1, 2, 3, 4]);
    let newline = message.iter().position(|byte| *byte == b'\n').unwrap();
    assert_eq!(&message[..newline], b"FRAME 9 1600 94 47 4 close 760 8 30 30");
    assert_eq!(&message[newline + 1..], &[1, 2, 3, 4]);
}

#[test]
fn a_shadow_request_names_the_scale_and_whether_the_window_is_focused_or_tiled() {
    let mut buffer = b"SHADOW 9 2 5\nSHADOW 10 1 0\n".to_vec();
    assert_eq!(
        take_request(&mut buffer),
        Ok(Some(Request::Shadow { id: 9, scale: 2, active: true, tiled: true }))
    );
    assert_eq!(
        take_request(&mut buffer),
        Ok(Some(Request::Shadow { id: 10, scale: 1, active: false, tiled: false }))
    );
    assert!(take_request(&mut b"SHADOW 1 9 0\n".to_vec()).is_err());
}

#[test]
fn a_shadow_reply_says_how_far_it_reaches_past_each_side() {
    let shadow = crate::shadow::CroppedShadow {
        width_px: 1,
        height_px: 1,
        insets: [10, 6, 10, 14],
        pixels: vec![1, 2, 3, 4],
    };
    let message = encode_shadow(3, &shadow);
    let corner = crate::shadow::CORNER;
    let mut expected = format!("SHADOW 3 1 1 10 6 10 14 {corner} 4\n").into_bytes();
    expected.extend_from_slice(&[1, 2, 3, 4]);
    assert_eq!(message, expected);
}

#[test]
fn a_menu_request_names_where_to_open_and_on_which_screen() {
    let mut buffer = b"MENU 12 640 47 2 12\nQEMU Monitor".to_vec();
    assert_eq!(
        take_request(&mut buffer),
        Ok(Some(Request::Menu {
            id: 12,
            x: 640,
            y: 47,
            maximized: true,
            above: false,
            monitor: "QEMU Monitor".into(),
        }))
    );
    let mut buffer = b"MENU 3 10 10 8 1\nM".to_vec();
    assert!(matches!(take_request(&mut buffer), Ok(Some(Request::Menu { above: true, maximized: false, .. }))));
    assert!(take_request(&mut b"MENU 1 -5 0 0 0\n".to_vec()).is_err());
}

#[test]
fn the_chosen_menu_entry_goes_back_as_a_single_safe_word() {
    assert_eq!(super::encode_action(12, "toggle-maximize"), b"ACTION 12 toggle-maximize\n".to_vec());
    assert_eq!(super::encode_action(3, "close\nRENDER"), b"ACTION 3 closeRENDER\n".to_vec());
}

#[test]
fn lunox_can_open_and_close_the_not_responding_dialog() {
    let mut buffer = b"HANG 4 5\nFilesCLOSE 4\n".to_vec();
    assert_eq!(
        take_request(&mut buffer),
        Ok(Some(Request::Hang { id: 4, app_name: "Files".into() }))
    );
    assert_eq!(take_request(&mut buffer), Ok(Some(Request::Close { id: 4 })));
}
