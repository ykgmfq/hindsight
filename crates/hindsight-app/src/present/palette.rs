//! Mark colours per system style, from the GNOME palette. GTK-free: plain RGBA values.

use hindsight_notation::Role;

/// A colour with channels from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// The system appearance the notation is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Light,
    Dark,
    HighContrast,
}

pub const ROLES: [Role; 6] = [
    Role::Ink,
    Role::Sharp,
    Role::Flat,
    Role::Early,
    Role::Late,
    Role::Attention,
];

impl Rgba {
    /// From a `0xRRGGBB` value.
    pub fn from_hex(rgb: u32) -> Rgba {
        let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
        Rgba {
            r: channel(16),
            g: channel(8),
            b: channel(0),
            a: 1.0,
        }
    }
}

/// The colour of `role` in `style`. Direction is also carried by shape, never by colour alone.
pub fn colour(style: Style, role: Role) -> Rgba {
    // GNOME palette hues (orange, blue, purple, green, red), lightened on dark and darkened
    // for high contrast until each reaches its contrast target on the canvas and on the card of
    // the details rows. The dark purple is lightened beyond the GNOME hue for the card.
    let rgb = match (style, role) {
        (Style::Light, Role::Ink) => 0x241f31,
        (Style::Light, Role::Sharp) => 0xc64600,
        (Style::Light, Role::Flat) => 0x1c71d8,
        (Style::Light, Role::Early) => 0x9141ac,
        (Style::Light, Role::Late) => 0x1a7f4b,
        (Style::Light, Role::Attention) => 0xe01b24,

        (Style::Dark, Role::Ink) => 0xffffff,
        (Style::Dark, Role::Sharp) => 0xffa348,
        (Style::Dark, Role::Flat) => 0x62a0ea,
        (Style::Dark, Role::Early) => 0xc874d2,
        (Style::Dark, Role::Late) => 0x57e389,
        (Style::Dark, Role::Attention) => 0xf66151,

        (Style::HighContrast, Role::Ink) => 0x000000,
        (Style::HighContrast, Role::Sharp) => 0x8f3300,
        (Style::HighContrast, Role::Flat) => 0x0f4a9e,
        (Style::HighContrast, Role::Early) => 0x613583,
        (Style::HighContrast, Role::Late) => 0x0d5c32,
        (Style::HighContrast, Role::Attention) => 0xa51d2d,
    };
    Rgba::from_hex(rgb)
}

/// The notation background, Adwaita's view colour in each style.
pub fn canvas(style: Style) -> Rgba {
    Rgba::from_hex(match style {
        Style::Light | Style::HighContrast => 0xffffff,
        Style::Dark => 0x242424,
    })
}

/// The boxed-list row colour of each style, Adwaita's card colour: what the symbols of the note
/// details are drawn on.
pub fn card(style: Style) -> Rgba {
    Rgba::from_hex(match style {
        Style::Light | Style::HighContrast => 0xffffff,
        Style::Dark => 0x3d3d3d,
    })
}
