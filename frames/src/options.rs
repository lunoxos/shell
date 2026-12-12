use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Close,
    Maximize,
    Minimize,
}

impl Button {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "close" => Some(Self::Close),
            "maximize" => Some(Self::Maximize),
            "minimize" => Some(Self::Minimize),
            _ => None,
        }
    }

    pub fn style_class(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Maximize => "maximize",
            Self::Minimize => "minimize",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub title: String,
    pub width: i32,
    pub scale: i32,
    pub active: bool,
    pub maximized: bool,
    pub tiled: bool,
    pub hovered: Option<Button>,
    pub pressed: Option<Button>,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            title: "Lunox".into(),
            width: 800,
            scale: 1,
            active: true,
            maximized: false,
            tiled: false,
            hovered: None,
            pressed: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    Preview { frame: Frame, output: PathBuf, shadow: bool },
    Serve { socket: PathBuf },
}

pub const USAGE: &str = "usage: lunox-frames --serve SOCKET | lunox-frames --preview OUT.png [--title TEXT] [--width PX] [--scale N] [--backdrop] [--maximized] [--tiled] [--shadow] [--hover close|maximize|minimize] [--pressed close|maximize|minimize]";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut frame = Frame::default();
    let mut output = None;
    let mut shadow = false;
    let mut saw_any = false;
    while let Some(arg) = args.next() {
        saw_any = true;
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--serve" => return Ok(Command::Serve { socket: PathBuf::from(value("--serve")?) }),
            "--preview" => output = Some(PathBuf::from(value("--preview")?)),
            "--title" => frame.title = value("--title")?,
            "--width" => {
                frame.width = value("--width")?
                    .parse::<i32>()
                    .ok()
                    .filter(|width| (1..=16384).contains(width))
                    .ok_or("--width must be between 1 and 16384")?
            }
            "--scale" => {
                frame.scale = value("--scale")?
                    .parse::<i32>()
                    .ok()
                    .filter(|scale| (1..=4).contains(scale))
                    .ok_or("--scale must be between 1 and 4")?
            }
            "--backdrop" => frame.active = false,
            "--maximized" => frame.maximized = true,
            "--tiled" => frame.tiled = true,
            "--shadow" => shadow = true,
            "--hover" => {
                frame.hovered = Some(
                    Button::from_name(&value("--hover")?).ok_or("--hover must be close, maximize or minimize")?,
                )
            }
            "--pressed" => {
                frame.pressed = Some(
                    Button::from_name(&value("--pressed")?).ok_or("--pressed must be close, maximize or minimize")?,
                )
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    match output {
        Some(output) => Ok(Command::Preview { frame, output, shadow }),
        None if !saw_any => Ok(Command::Help),
        None => Err("--preview OUT.png is required".into()),
    }
}

#[cfg(test)]
#[path = "../tests/options.rs"]
mod tests;
