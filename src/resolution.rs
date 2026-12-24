//! A resolution a session is set to, whatever size its window has.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::connection::Scaling;

/// The smallest and largest side a server takes (MS-RDPEDISP).
pub(crate) const SIDES: std::ops::RangeInclusive<u16> = 200..=8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Resolution {
    pub(crate) width: u16,
    pub(crate) height: u16,
}

impl Resolution {
    /// The ones offered by name; any other is typed in.
    pub(crate) const PRESETS: [Self; 9] = [
        Self::raw(1280, 720),
        Self::raw(1280, 800),
        Self::raw(1366, 768),
        Self::raw(1600, 900),
        Self::raw(1920, 1080),
        Self::raw(1920, 1200),
        Self::raw(2560, 1440),
        Self::raw(3440, 1440),
        Self::raw(3840, 2160),
    ];

    const fn raw(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// The nearest one servers take: each side within `SIDES`, and an even
    /// width.
    pub(crate) fn new(width: u16, height: u16) -> Self {
        let side = |n: u16| n.clamp(*SIDES.start(), *SIDES.end());
        Self::raw(side(width) & !1, side(height))
    }

    /// `1920x1080`, or None for text that names no resolution.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (width, height) = text.trim().split_once(['x', 'X', '×'])?;
        Self::of(width, height)
    }

    /// The two sides as text, or None unless both are numbers above zero.
    pub(crate) fn of(width: &str, height: &str) -> Option<Self> {
        let side = |text: &str| text.trim().parse::<u16>().ok().filter(|&n| n > 0);
        Some(Self::new(side(width)?, side(height)?))
    }

    /// As it is stored, and as an action's target names it.
    pub(crate) fn key(self) -> String {
        format!("{}x{}", self.width, self.height)
    }

    /// As it is shown.
    pub(crate) fn label(self) -> String {
        format!("{} × {}", self.width, self.height)
    }
}

impl Scaling {
    /// How a desktop of this resolution is shown: a fixed one can't take
    /// the window's size, and is scaled to it instead.
    pub(crate) fn with(self, resolution: Option<Resolution>) -> Self {
        match self {
            Self::Resize if resolution.is_some() => Self::Fit,
            scaling => scaling,
        }
    }
}

/// Stored as text, for `#[serde(with)]`. Text that doesn't read as a
/// resolution is none, not an error that would set aside the whole file.
pub(crate) mod text {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        resolution: &Option<Resolution>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        resolution.map(Resolution::key).serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Resolution>, D::Error> {
        Ok(Resolution::parse(&String::deserialize(deserializer)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::Connection;

    #[test]
    fn reads_what_people_and_files_write() {
        let full_hd = Resolution::raw(1920, 1080);
        assert_eq!(Resolution::parse("1920x1080"), Some(full_hd));
        assert_eq!(Resolution::parse(" 1920 × 1080 "), Some(full_hd));
        assert_eq!(Resolution::parse(&full_hd.key()), Some(full_hd));
        assert_eq!(Resolution::parse(&full_hd.label()), Some(full_hd));
        for junk in ["", "1920", "x", "0x0", "-1x5", "99999x5", "wide"] {
            assert_eq!(Resolution::parse(junk), None, "{junk}");
        }
    }

    #[test]
    fn stays_within_what_servers_take() {
        assert_eq!(Resolution::new(1367, 767), Resolution::raw(1366, 767));
        assert_eq!(Resolution::new(1, 9000), Resolution::raw(200, 8192));
        for preset in Resolution::PRESETS {
            assert_eq!(Resolution::new(preset.width, preset.height), preset);
        }
    }

    #[test]
    fn a_connection_stores_it_beside_the_scaling() {
        let mut c = Connection {
            resolution: Some(Resolution::raw(1600, 900)),
            ..Connection::default()
        };
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("resolution = \"1600x900\""));
        assert_eq!(toml::from_str::<Connection>(&text).unwrap(), c);
        c.resolution = None;
        assert!(!toml::to_string(&c).unwrap().contains("resolution"));
        // What a later version might write doesn't cost the connection.
        let odd: Connection = toml::from_str("host = \"box\"\nresolution = \"auto\"\n").unwrap();
        assert_eq!((odd.host.as_str(), odd.resolution), ("box", None));
    }

    #[test]
    fn a_fixed_one_is_never_resized_to_the_window() {
        let fixed = Some(Resolution::raw(1280, 720));
        assert_eq!(Scaling::Resize.with(fixed), Scaling::Fit);
        assert_eq!(Scaling::Actual.with(fixed), Scaling::Actual);
        assert_eq!(Scaling::Resize.with(None), Scaling::Resize);
    }
}
