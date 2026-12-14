#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OsdKind {
    Volume,
    Microphone,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OsdLevel {
    pub kind: OsdKind,
    pub percent: u32,
    pub muted: bool,
}

pub fn parse_osd(rest: &str) -> Option<OsdLevel> {
    let mut parts = rest.split_whitespace();
    let kind = match parts.next()? {
        "volume" => OsdKind::Volume,
        "microphone" => OsdKind::Microphone,
        "brightness" => OsdKind::Brightness,
        _ => return None,
    };
    let percent = parts.next()?.parse().ok()?;
    let muted = parts.next()? == "1";
    Some(OsdLevel { kind, percent, muted })
}

pub fn osd_icon(level: OsdLevel) -> &'static str {
    match level.kind {
        OsdKind::Brightness => "display-brightness-symbolic",
        OsdKind::Microphone if level.muted => "microphone-sensitivity-muted-symbolic",
        OsdKind::Microphone => "microphone-sensitivity-high-symbolic",
        OsdKind::Volume if level.muted || level.percent == 0 => "audio-volume-muted-symbolic",
        OsdKind::Volume if level.percent < 34 => "audio-volume-low-symbolic",
        OsdKind::Volume if level.percent < 67 => "audio-volume-medium-symbolic",
        OsdKind::Volume => "audio-volume-high-symbolic",
    }
}

pub fn osd_fill(level: OsdLevel) -> f64 {
    if level.muted {
        return 0.0;
    }
    (level.percent as f64 / 100.0).clamp(0.0, 1.0)
}

#[cfg(test)]
#[path = "../tests/osd.rs"]
mod tests;
