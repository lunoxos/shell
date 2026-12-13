use crate::options::{Button, Frame};

pub const MAX_TITLE_BYTES: usize = 4096;
pub const MAX_HEADER_BYTES: usize = 256;
pub const FLAG_ACTIVE: u32 = 1;
pub const FLAG_MAXIMIZED: u32 = 2;
pub const FLAG_TILED: u32 = 4;
pub const FLAG_ABOVE: u32 = 8;

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Render { id: u32, frame: Frame },
    Shadow { id: u32, scale: i32, active: bool, tiled: bool },
    Menu { id: u32, x: i32, y: i32, maximized: bool, above: bool, monitor: String },
    Hang { id: u32, app_name: String },
    Close { id: u32 },
}

fn button_token(token: &str) -> Result<Option<Button>, String> {
    match token {
        "none" => Ok(None),
        name => Button::from_name(name)
            .map(Some)
            .ok_or_else(|| format!("unknown button {name}")),
    }
}

fn number<T: std::str::FromStr>(token: Option<&str>, what: &str) -> Result<T, String> {
    token
        .and_then(|token| token.parse().ok())
        .ok_or_else(|| format!("bad or missing {what}"))
}

pub fn take_request(buffer: &mut Vec<u8>) -> Result<Option<Request>, String> {
    let Some(newline) = buffer.iter().position(|byte| *byte == b'\n') else {
        if buffer.len() > MAX_HEADER_BYTES {
            return Err("request header is too long".into());
        }
        return Ok(None);
    };
    let header = std::str::from_utf8(&buffer[..newline])
        .map_err(|_| "request header is not UTF-8".to_string())?
        .to_string();
    let mut tokens = header.split(' ');
    match tokens.next() {
        Some("RENDER") => {
            let id = number(tokens.next(), "frame id")?;
            let width: i32 = number(tokens.next(), "width")?;
            let scale: i32 = number(tokens.next(), "scale")?;
            let flags: u32 = number(tokens.next(), "flags")?;
            let hovered = button_token(tokens.next().ok_or("missing hovered button")?)?;
            let pressed = button_token(tokens.next().ok_or("missing pressed button")?)?;
            let title_bytes: usize = number(tokens.next(), "title length")?;
            if !(1..=16384).contains(&width) || !(1..=4).contains(&scale) || title_bytes > MAX_TITLE_BYTES {
                return Err(format!("request out of range: {header}"));
            }
            let end = newline + 1 + title_bytes;
            if buffer.len() < end {
                return Ok(None);
            }
            let title = String::from_utf8_lossy(&buffer[newline + 1..end]).into_owned();
            buffer.drain(..end);
            Ok(Some(Request::Render {
                id,
                frame: Frame {
                    title,
                    width,
                    scale,
                    active: flags & FLAG_ACTIVE != 0,
                    maximized: flags & FLAG_MAXIMIZED != 0,
                    tiled: flags & FLAG_TILED != 0,
                    hovered,
                    pressed,
                },
            }))
        }
        Some("SHADOW") => {
            let id = number(tokens.next(), "shadow id")?;
            let scale: i32 = number(tokens.next(), "scale")?;
            let flags: u32 = number(tokens.next(), "flags")?;
            if !(1..=4).contains(&scale) {
                return Err(format!("request out of range: {header}"));
            }
            buffer.drain(..=newline);
            Ok(Some(Request::Shadow {
                id,
                scale,
                active: flags & FLAG_ACTIVE != 0,
                tiled: flags & FLAG_TILED != 0,
            }))
        }
        Some("HANG") => {
            let id = number(tokens.next(), "dialog id")?;
            let name_bytes: usize = number(tokens.next(), "name length")?;
            if name_bytes > MAX_TITLE_BYTES {
                return Err(format!("request out of range: {header}"));
            }
            let end = newline + 1 + name_bytes;
            if buffer.len() < end {
                return Ok(None);
            }
            let app_name = String::from_utf8_lossy(&buffer[newline + 1..end]).into_owned();
            buffer.drain(..end);
            Ok(Some(Request::Hang { id, app_name }))
        }
        Some("CLOSE") => {
            let id = number(tokens.next(), "dialog id")?;
            buffer.drain(..=newline);
            Ok(Some(Request::Close { id }))
        }
        Some("MENU") => {
            let id = number(tokens.next(), "menu id")?;
            let x: i32 = number(tokens.next(), "x")?;
            let y: i32 = number(tokens.next(), "y")?;
            let flags: u32 = number(tokens.next(), "flags")?;
            let monitor_bytes: usize = number(tokens.next(), "monitor length")?;
            if monitor_bytes > MAX_TITLE_BYTES || !(0..=65535).contains(&x) || !(0..=65535).contains(&y) {
                return Err(format!("request out of range: {header}"));
            }
            let end = newline + 1 + monitor_bytes;
            if buffer.len() < end {
                return Ok(None);
            }
            let monitor = String::from_utf8_lossy(&buffer[newline + 1..end]).into_owned();
            buffer.drain(..end);
            Ok(Some(Request::Menu {
                id,
                x,
                y,
                maximized: flags & FLAG_MAXIMIZED != 0,
                above: flags & FLAG_ABOVE != 0,
                monitor,
            }))
        }
        _ => Err(format!("unknown request {header}")),
    }
}

pub fn encode_frame(
    id: u32,
    width_px: i32,
    height_px: i32,
    logical_height: i32,
    buttons: &[(Button, [i32; 4])],
    pixels: &[u8],
) -> Vec<u8> {
    let mut header = format!("FRAME {id} {width_px} {height_px} {logical_height} {}", pixels.len());
    for (button, [x, y, w, h]) in buttons {
        header.push_str(&format!(" {} {x} {y} {w} {h}", button.style_class()));
    }
    header.push('\n');
    let mut message = header.into_bytes();
    message.extend_from_slice(pixels);
    message
}

pub fn encode_shadow(id: u32, shadow: &crate::shadow::CroppedShadow) -> Vec<u8> {
    let [left, top, right, bottom] = shadow.insets;
    let mut message = format!(
        "SHADOW {id} {} {} {left} {top} {right} {bottom} {} {}\n",
        shadow.width_px,
        shadow.height_px,
        crate::shadow::CORNER,
        shadow.pixels.len()
    )
    .into_bytes();
    message.extend_from_slice(&shadow.pixels);
    message
}

pub fn encode_action(id: u32, action: &str) -> Vec<u8> {
    let action: String = action.chars().filter(|character| character.is_ascii_alphanumeric() || *character == '-').collect();
    format!("ACTION {id} {action}\n").into_bytes()
}

pub const THEME_CHANGED: &[u8] = b"THEME\n";

#[cfg(test)]
#[path = "../tests/protocol.rs"]
mod tests;
