use ksni::Icon;
use std::collections::HashMap;
use std::sync::Mutex;

// The tray carries only the silhouette of the logo's mark, `path7` in docs/assets/logo.svg,
// since Plasma draws tray icons as flat shapes in one colour. It is drawn from coverage rather
// than named because a theme icon the host cannot resolve renders as an invisible tray entry,
// and nothing guarantees the installed app icon is there when the tray asks.
//
// Each size is rasterised on its own by `rsvg-convert`, never scaled from the other, so the
// HiDPI icon has real edges instead of doubled pixels. The mark is 16 px wide at 22, leaving
// the 3 px margin Breeze tray icons sit in, and is centred on its own bounds rather than the
// logo's square. Kept as plain arrays because the shell has no image decoder of its own, and
// pulling one in to read two tiny masks would cost more than the masks do.

#[rustfmt::skip]
const MARK_22: [u8; 22 * 22] = [
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   8,  75,  85,  85,  85,  85,  85,  85,  85,  85,  85,  85,  85,  85,  75,   8,   0,   0,   0,
      0,   0,   0, 185, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 183,   0,   0,   0,
      0,   0,   0, 239, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 238,   0,   0,   0,
      0,   0,   0, 100, 227, 238, 238, 238, 249, 255, 255, 255, 255, 249, 238, 238, 238, 227,  99,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,  57, 241, 255, 255, 255, 255, 245,  66,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,  57, 241, 255, 255, 251, 249, 255, 255, 245,  64,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,  57, 241, 255, 255, 252,  90,  73, 248, 255, 255, 245,  66,   0,   0,   0,   0,   0,
      0,   0,   0,   0,  57, 241, 255, 255, 252,  90,   0,   0,  73, 248, 255, 255, 245,  66,   0,   0,   0,   0,
      0,   0,   0,  52, 241, 255, 255, 251,  86,   0,   0,   0,   0,  78, 249, 255, 255, 245,  57,   0,   0,   0,
      0,   0,   0, 177, 255, 255, 251,  86,   0,   0,   0,   0,   0,   0,  78, 249, 255, 255, 178,   0,   0,   0,
      0,   0,   0, 128, 255, 250,  86,   0,   0,   0,   0,   0,   0,   0,   0,  78, 247, 255, 121,   0,   0,   0,
      0,   0,   0,   1,  63,  36,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  29,  52,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
];

#[rustfmt::skip]
const MARK_44: [u8; 44 * 44] = [
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,  32, 129, 168, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 170, 168, 129,  30,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,  50, 242, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 241,  49,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0, 191, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 189,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0, 240, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 239,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0, 205, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 204,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,  78, 254, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 254,  76,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,  67, 178, 218, 221, 221, 221, 221, 221, 221, 230, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 233, 221, 221, 221, 221, 221, 221, 218, 178,  66,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 200, 255, 255, 255, 255, 255, 255, 255, 239, 230, 255, 255, 255, 255, 255, 255, 255, 213,  23,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 240,  54,  38, 229, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 240,  54,   0,   0,  38, 229, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 240,  54,   0,   0,   0,   0,  38, 229, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 240,  54,   0,   0,   0,   0,   0,   0,  38, 229, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,  15, 199, 255, 255, 255, 255, 255, 255, 255, 240,  54,   0,   0,   0,   0,   0,   0,   0,   0,  38, 229, 255, 255, 255, 255, 255, 255, 255, 216,  25,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   2, 189, 255, 255, 255, 255, 255, 255, 255, 239,  52,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  40, 230, 255, 255, 255, 255, 255, 255, 255, 201,   4,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,  78, 255, 255, 255, 255, 255, 255, 255, 239,  52,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  40, 230, 255, 255, 255, 255, 255, 255, 255,  84,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0, 118, 255, 255, 255, 255, 255, 255, 239,  52,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  40, 230, 255, 255, 255, 255, 255, 255, 119,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,  76, 255, 255, 255, 255, 255, 239,  52,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  40, 230, 255, 255, 255, 255, 255,  67,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   1, 181, 255, 255, 255, 234,  52,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  40, 222, 255, 255, 255, 162,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   3,  98, 155, 125,  21,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,  12, 104, 133,  76,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
];

const RESTING: [u8; 3] = [0xDC, 0xDC, 0xDC];
const AWAKE: [u8; 3] = [0xE9, 0xB4, 0x4C];

/// The palettes as `Theme.qml` names them, for the fire's colours. Its fire tokens are taken in
/// their dark light, since the tray's own grey mark assumes a dark panel.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Palette {
    #[default]
    Torch,
    Tide,
    Ember,
}

impl Palette {
    /// An unknown name burns in the torch, as `Theme.qml` falls back to it.
    pub fn named(name: &str) -> Self {
        match name {
            "tide" => Self::Tide,
            "ember" => Self::Ember,
            _ => Self::Torch,
        }
    }

    /// `fireEdge`, `fireCore` and `fireBase`. Outside the torch the core is Qt's
    /// `lighter(accent, 1.3)`, copied as Qt computes it.
    fn fire(self) -> [[u8; 3]; 3] {
        match self {
            Self::Torch => [[0xFF, 0xAB, 0x03], [0xFF, 0xF6, 0x12], [0xFF, 0xAB, 0x03]],
            Self::Tide => [[0x7A, 0xA2, 0xF7], [0xC0, 0xD4, 0xFF], [0xF7, 0x76, 0x8E]],
            Self::Ember => [[0xEF, 0x6D, 0x50], [0xFF, 0xA2, 0x8D], [0xE9, 0xB4, 0x4C]],
        }
    }
}

/// What burns above the mark while dictation runs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fire {
    #[default]
    Out,
    /// Listening: one of `FLAME_FRAMES` in a loop.
    Burning(Palette, u8),
    /// The words being worked out: a still glow low on the mark.
    Banked(Palette),
}

/// Two seconds at the six a second the tray is redrawn, every wave a whole number of turns so
/// the last frame leads back into the first.
pub const FLAME_FRAMES: u8 = 12;

/// Rows the mark moves down to make room for the flame, at 22 px. Its margin below is 2 px then.
const ROOM_22: usize = 3;

/// Straight rather than premultiplied alpha, which is what a StatusNotifierItem pixmap carries,
/// so the edge pixels keep the full colour and fade only through their alpha.
fn draw(colour: [u8; 3], edge: i32, coverage: &[u8]) -> Icon {
    let [red, green, blue] = colour;
    let data = coverage.iter().flat_map(|&alpha| [alpha, red, green, blue]).collect();

    Icon { width: edge, height: edge, data }
}

/// Several sizes so the panel can pick one without resampling on a HiDPI screen.
pub fn mark(awake: bool) -> Vec<Icon> {
    let colour = if awake { AWAKE } else { RESTING };
    vec![draw(colour, 22, &MARK_22), draw(colour, 44, &MARK_44)]
}

/// The mark with `fire` above it. Every frame of one palette and state is drawn once and kept,
/// since the tray asks for the icon six times a second while dictation listens.
pub fn burning(awake: bool, fire: Fire) -> Vec<Icon> {
    type Drawn = HashMap<(bool, Fire), Vec<Icon>>;
    static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);

    if fire == Fire::Out {
        return mark(awake);
    }
    let mut drawn = DRAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let drawn = drawn.get_or_insert_with(HashMap::new);
    if !drawn.contains_key(&(awake, fire)) {
        let (palette, keep) = match fire {
            Fire::Burning(palette, _) => (palette, true),
            Fire::Banked(palette) => (palette, false),
            Fire::Out => unreachable!("answered above"),
        };
        // One palette's frames at a time: a change of theme mid dictation leaves the old ones.
        drawn.retain(|(_, kept), _| match kept {
            Fire::Burning(other, _) | Fire::Banked(other) => *other == palette,
            Fire::Out => false,
        });
        let colour = if awake { AWAKE } else { RESTING };
        if keep {
            for frame in 0..FLAME_FRAMES {
                drawn.insert(
                    (awake, Fire::Burning(palette, frame)),
                    lit(colour, palette, Flame::at(frame)),
                );
            }
        } else {
            drawn.insert((awake, fire), lit(colour, palette, Flame::BANKED));
        }
    }
    drawn.get(&(awake, fire)).cloned().unwrap_or_else(|| mark(awake))
}

/// One flame's shape, in fractions of the icon's edge so both sizes draw the same fire.
#[derive(Clone, Copy)]
struct Flame {
    tip: f32,
    lean: f32,
    half: f32,
    core: f32,
}

impl Flame {
    const BANKED: Flame = Flame { tip: 0.27, lean: 0.0, half: 0.16, core: 0.0 };

    fn at(frame: u8) -> Flame {
        let turn = std::f32::consts::TAU * f32::from(frame) / f32::from(FLAME_FRAMES);
        let tall = 1.0 + 0.1 * (3.0 * turn + 0.5).sin() + 0.06 * (turn + 2.0).sin();
        Flame {
            tip: BASE - REACH * tall,
            lean: 0.06 * turn.sin() + 0.03 * (2.0 * turn + 1.0).sin(),
            half: 0.12 + 0.01 * (2.0 * turn).cos(),
            core: 0.55,
        }
    }

    /// Whether a tongue `scale` times this one's size covers the point (x, y): a round foot on
    /// the base and sides narrowing to a tip that leans with the frame.
    fn covers(&self, x: f32, y: f32, scale: f32) -> bool {
        let half = self.half * scale;
        let tip = BASE - (BASE - self.tip) * scale;
        if y >= BASE {
            return (x - 0.5).powi(2) + (y - BASE).powi(2) <= half * half;
        }
        if y < tip {
            return false;
        }
        let up = (BASE - y) / (BASE - tip);
        let centre = 0.5 + self.lean * up * up;
        (x - centre).abs() <= half * (1.0 - up).powf(0.75) * (1.0 + 0.6 * up * (1.0 - up))
    }
}

/// Where every flame stands, hidden under the mark's top bar once the mark has moved down.
const BASE: f32 = 0.42;
/// An ordinary flame's height, which the tallest frame stretches to just inside the top edge.
const REACH: f32 = 0.32;

fn lit(mark: [u8; 3], palette: Palette, flame: Flame) -> Vec<Icon> {
    vec![
        drawn_with(mark, palette, flame, 22, &MARK_22),
        drawn_with(mark, palette, flame, 44, &MARK_44),
    ]
}

fn drawn_with(mark: [u8; 3], palette: Palette, flame: Flame, edge: i32, coverage: &[u8]) -> Icon {
    const SAMPLES: usize = 4;
    let [outer, core, base] = palette.fire();
    let size = edge as usize;
    let room = ROOM_22 * size / 22;
    let mut data = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let (mut tongue, mut heart) = (0.0, 0.0);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (column as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    let y = (row as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    if flame.covers(x, y, 1.0) {
                        tongue += 1.0;
                    }
                    if flame.core > 0.0 && flame.covers(x, y, flame.core) {
                        heart += 1.0;
                    }
                }
            }
            let samples = (SAMPLES * SAMPLES) as f32;
            let flame_colour = if flame.core > 0.0 { outer } else { base };
            let mut pixel = over([0.0; 4], flame_colour, tongue / samples);
            pixel = over(pixel, core, heart / samples);
            let shown = row.checked_sub(room).map_or(0, |from| coverage[from * size + column]);
            pixel = over(pixel, mark, f32::from(shown) / 255.0);
            let [alpha, red, green, blue] = pixel;
            data.extend([alpha, red, green, blue].map(|part| (part * 255.0).round() as u8));
        }
    }
    Icon { width: edge, height: edge, data }
}

/// `colour` at `amount` laid over a straight-alpha ARGB pixel in fractions.
fn over(under: [f32; 4], colour: [u8; 3], amount: f32) -> [f32; 4] {
    let [below, red, green, blue] = under;
    let alpha = amount + below * (1.0 - amount);
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let mix = |top: u8, bottom: f32| {
        (f32::from(top) / 255.0 * amount + bottom * below * (1.0 - amount)) / alpha
    };
    [alpha, mix(colour[0], red), mix(colour[1], green), mix(colour[2], blue)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(icon: &Icon) -> Vec<u8> {
        icon.data.chunks(4).map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn both_sizes_are_whole_square_pixmaps() {
        let icons = mark(false);
        let edges: Vec<i32> = icons.iter().map(|icon| icon.width).collect();

        assert_eq!(edges, [22, 44]);
        for icon in &icons {
            assert_eq!(icon.width, icon.height);
            assert_eq!(icon.data.len(), (icon.width * icon.height * 4) as usize);
        }
    }

    #[test]
    fn the_mark_carries_its_state_in_colour_alone() {
        for (resting, awake) in mark(false).iter().zip(mark(true).iter()) {
            assert_eq!(alpha(resting), alpha(awake), "the two states drew different shapes");
            assert_ne!(resting.data, awake.data, "both states drew the same colour");
        }
    }

    #[test]
    fn a_margin_stays_clear_on_every_side() {
        for icon in mark(false) {
            let edge = icon.width as usize;
            let margin = edge * 3 / 22;
            let coverage = alpha(&icon);

            for y in 0..edge {
                for x in 0..edge {
                    let inside = (margin..edge - margin).contains(&x)
                        && (margin..edge - margin).contains(&y);
                    if !inside {
                        assert_eq!(coverage[y * edge + x], 0, "{edge} px icon drew at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn edges_are_smoothed_and_the_body_is_solid() {
        for icon in mark(false) {
            let coverage = alpha(&icon);
            assert!(coverage.contains(&255), "{} px icon has no solid body", icon.width);
            assert!(
                coverage.iter().any(|&a| a > 0 && a < 255),
                "{} px icon has hard edges",
                icon.width
            );
        }
    }

    fn burning_frames(palette: Palette) -> Vec<Vec<Icon>> {
        (0..FLAME_FRAMES).map(|frame| burning(false, Fire::Burning(palette, frame))).collect()
    }

    #[test]
    fn the_flame_moves_from_frame_to_frame_and_stays_inside_the_icon() {
        for palette in [Palette::Torch, Palette::Tide, Palette::Ember] {
            let frames = burning_frames(palette);
            assert!(frames.windows(2).all(|pair| pair[0][0].data != pair[1][0].data));
            for icons in &frames {
                for icon in icons {
                    let edge = icon.width as usize;
                    assert_eq!(icon.data.len(), edge * edge * 4);
                    let coverage = alpha(icon);
                    assert!(
                        coverage[..edge].iter().all(|&a| a == 0),
                        "{edge} px drew on its top row"
                    );
                    let above_mark = ROOM_22 * edge / 22 + edge * 5 / 22;
                    assert!(
                        coverage[edge..above_mark * edge].iter().any(|&a| a > 128),
                        "{edge} px drew no flame above the mark"
                    );
                }
            }
        }
    }

    #[test]
    fn the_banked_fire_is_lower_than_any_flame_and_still() {
        let banked = burning(true, Fire::Banked(Palette::Torch));
        assert_eq!(banked[0].data, burning(true, Fire::Banked(Palette::Torch))[0].data);
        let first_lit_row = |icon: &Icon| {
            let edge = icon.width as usize;
            alpha(icon).chunks(edge).position(|row| row.iter().any(|&a| a > 64)).unwrap()
        };
        for icons in burning_frames(Palette::Torch) {
            assert!(first_lit_row(&banked[0]) > first_lit_row(&icons[0]));
        }
    }

    #[test]
    fn with_the_fire_out_the_mark_is_drawn_as_ever() {
        assert_eq!(burning(true, Fire::Out)[1].data, mark(true)[1].data);
    }

    /// The text of one palette's dark shade in `Theme.qml`.
    fn dark_shade(theme: &str, palette: &str) -> String {
        let from = theme.find(&format!("{palette}: {{")).expect("palette in Theme.qml");
        let dark = from + theme[from..].find("dark: {").expect("dark shade");
        let end = dark + theme[dark..].find('}').expect("shade closes");
        theme[dark..end].to_owned()
    }

    #[test]
    fn the_fire_burns_in_the_colours_theme_qml_gives_it() {
        let theme = include_str!("../qml/Theme.qml");
        let hex = |[red, green, blue]: [u8; 3]| format!("#{red:02X}{green:02X}{blue:02X}");

        let [edge, core, base] = Palette::Torch.fire();
        assert!(
            theme.contains(&format!(
                "fireEdge: designersColours ? \"{}\"",
                hex(edge).to_lowercase()
            ))
        );
        assert!(
            theme.contains(&format!(
                "fireCore: designersColours ? \"{}\"",
                hex(core).to_lowercase()
            ))
        );
        assert!(
            theme.contains(&format!(
                "fireBase: designersColours ? \"{}\"",
                hex(base).to_lowercase()
            ))
        );
        for (palette, name) in [(Palette::Tide, "tide"), (Palette::Ember, "ember")] {
            let [edge, _, base] = palette.fire();
            let shade = dark_shade(theme, name);
            assert!(shade.contains(&format!("accent: \"{}\"", hex(edge))), "{name} accent");
            assert!(shade.contains(&format!("ember: \"{}\"", hex(base))), "{name} ember");
        }
        assert!(theme.contains("Qt.lighter(accent, dark ? 1.3"));
    }

    #[test]
    fn the_large_icon_is_drawn_rather_than_doubled() {
        let doubled: Vec<u8> =
            (0..44 * 44).map(|index| MARK_22[(index / 44 / 2) * 22 + (index % 44) / 2]).collect();

        assert_ne!(MARK_44.to_vec(), doubled);
    }
}
