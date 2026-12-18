use lunox_plugin::{
    Event, Shell,
    dbus::{self, gio},
    glib,
};
use std::{cell::RefCell, process::Command, rc::Rc, time::Duration};

const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

pub fn parse_volume(text: &str) -> Option<(f64, bool)> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let mut parts = rest.split_whitespace();
    let level: f64 = parts.next()?.parse().ok()?;
    let muted = parts.any(|part| part == "[MUTED]");
    Some(((level * 100.0).round(), muted))
}

pub fn volume_icon(percent: f64, muted: bool) -> &'static str {
    if muted || percent <= 0.0 {
        "audio-volume-muted-symbolic"
    } else if percent < 34.0 {
        "audio-volume-low-symbolic"
    } else if percent < 67.0 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

pub fn fraction(position: i64, length: i64) -> f64 {
    if length <= 0 { 0.0 } else { (position as f64 / length as f64).clamp(0.0, 1.0) }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    pub name: String,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub playing: bool,
    pub fraction: f64,
}

pub fn pick(players: &[Playing]) -> Option<&Playing> {
    players.iter().find(|player| player.playing).or(players.first())
}

fn wpctl(args: &[&str]) -> Option<String> {
    let output = Command::new("wpctl").args(args).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn read_player(connection: &gio::DBusConnection, name: String) -> Option<Playing> {
    let properties = dbus::properties(connection, &name, MPRIS_PATH, PLAYER)?;
    let status: String = dbus::value(&properties, "PlaybackStatus").unwrap_or_default();
    let metadata = properties.lookup_value("Metadata", None).map(|metadata| glib::VariantDict::new(Some(&metadata)));
    let text = |key: &str| metadata.as_ref().and_then(|metadata| dbus::value::<String>(metadata, key)).unwrap_or_default();
    let artist = metadata
        .as_ref()
        .and_then(|metadata| dbus::value::<Vec<String>>(metadata, "xesam:artist"))
        .unwrap_or_default()
        .join(", ");
    let length = metadata
        .as_ref()
        .and_then(|metadata| {
            dbus::value::<i64>(metadata, "mpris:length").or_else(|| dbus::value::<u64>(metadata, "mpris:length").map(|length| length as i64))
        })
        .unwrap_or(0);
    let position: i64 = dbus::value(&properties, "Position").unwrap_or(0);
    let art = text("mpris:artUrl");
    Some(Playing {
        title: text("xesam:title"),
        artist,
        art: art
            .starts_with("file://")
            .then(|| glib::filename_from_uri(&art).ok())
            .flatten()
            .map(|(path, _)| path.to_string_lossy().into_owned()),
        playing: status == "Playing",
        fraction: fraction(position, length),
        name,
    })
}

fn players(connection: &gio::DBusConnection) -> Vec<Playing> {
    let Ok(reply) = dbus::call(connection, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None)
    else {
        return Vec::new();
    };
    let names: Vec<String> = reply.child_value(0).get().unwrap_or_default();
    names
        .into_iter()
        .filter(|name| name.starts_with(MPRIS_PREFIX))
        .filter_map(|name| read_player(connection, name))
        .collect()
}

struct Audio {
    shell: Shell,
    volume: Option<(f64, bool)>,
    player: Option<String>,
    session: Option<gio::DBusConnection>,
}

impl Audio {
    fn show_volume(&self, percent: f64, muted: bool) {
        let icon = volume_icon(percent, muted);
        self.shell.set("root", "icon-name", icon);
        self.shell.set("mute", "icon-name", icon);
        self.shell.set("volume", "sensitive", !muted);
    }

    fn refresh(&mut self) {
        let shell = self.shell;
        if let Some((percent, muted)) = wpctl(&["get-volume", SINK]).as_deref().and_then(parse_volume)
            && self.volume != Some((percent, muted))
        {
            self.volume = Some((percent, muted));
            self.show_volume(percent, muted);
            shell.set("level", "value", percent);
        }

        let players = self.session.as_ref().map(players).unwrap_or_default();
        let current = pick(&players);
        shell.set("player", "visible", current.is_some());
        shell.set("player-separator", "visible", current.is_some());
        self.player = current.map(|player| player.name.clone());
        let Some(player) = current else {
            return;
        };
        shell.set("title", "label", &player.title);
        shell.set("artist", "label", &player.artist);
        shell.set("artist", "visible", !player.artist.is_empty());
        shell.set("progress", "fraction", player.fraction);
        shell.set("play", "icon-name", if player.playing { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" });
        match &player.art {
            Some(path) => {
                shell.set("art", "file", path);
                shell.set("art", "visible", true);
            }
            None => shell.set("art", "visible", false),
        }
    }

    fn volume_changed(&mut self, percent: f64) {
        let muted = self.volume.is_some_and(|(_, muted)| muted);
        if self.volume.is_some_and(|(shown, _)| (shown - percent).abs() < 0.5) {
            return;
        }
        self.volume = Some((percent, muted));
        self.show_volume(percent, muted);
        let level = format!("{:.2}", percent / 100.0);
        if wpctl(&["set-volume", SINK, &level]).is_none() {
            eprintln!("lunox-audio: wpctl could not set the volume to {level}");
        }
    }

    fn control(&mut self, method: &str) {
        if let (Some(session), Some(player)) = (&self.session, &self.player)
            && let Err(error) = dbus::call(session, player, MPRIS_PATH, PLAYER, method, None)
        {
            eprintln!("lunox-audio: {error}");
        }
        self.refresh();
    }
}

fn main() {
    let shell = Shell;
    let audio = Rc::new(RefCell::new(Audio { shell, volume: None, player: None, session: dbus::bus(false) }));
    shell.listen_with("level", "value-changed", "value");
    for button in ["mute", "previous", "play", "next", "settings"] {
        shell.listen(button, "clicked");
    }
    audio.borrow_mut().refresh();
    {
        let audio = audio.clone();
        glib::timeout_add_local(Duration::from_secs(1), move || {
            audio.borrow_mut().refresh();
            glib::ControlFlow::Continue
        });
    }

    lunox_plugin::run(move |event| {
        let Event::Signal { target, signal, value } = event else {
            return;
        };
        let mut audio = audio.borrow_mut();
        match (target.as_str(), signal.as_str()) {
            ("level", "value-changed") => {
                if let Some(percent) = value.and_then(|value| value.parse::<f64>().ok()) {
                    audio.volume_changed(percent.round());
                }
            }
            ("mute", "clicked") => {
                if wpctl(&["set-mute", SINK, "toggle"]).is_none() {
                    eprintln!("lunox-audio: wpctl could not mute or unmute");
                }
                audio.refresh();
            }
            ("previous", "clicked") => audio.control("Previous"),
            ("play", "clicked") => audio.control("PlayPause"),
            ("next", "clicked") => audio.control("Next"),
            ("settings", "clicked") => {
                shell.set("popover", "visible", false);
                shell.open_settings("audio");
            }
            _ => {}
        }
    });
}

#[cfg(test)]
#[path = "../tests/main.rs"]
mod tests;
