use telar::{Color, Declared, TextStyle, ThemeTokens};

use crate::FontsConfig;

/// Semantic text sizes, each a step off the theme's base [`font_size`](NordTheme::font_size).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRole {
    /// Small secondary text: badges, pills, chip labels, notification bodies.
    Caption,
    /// Default body text.
    Body,
    /// Section/panel headers.
    Title,
    /// Large display text, e.g. the clock face.
    Display,
}

impl FontRole {
    pub const ALL: [FontRole; 4] = [
        FontRole::Display,
        FontRole::Title,
        FontRole::Body,
        FontRole::Caption,
    ];

    pub fn id(self) -> &'static str {
        match self {
            FontRole::Display => "display",
            FontRole::Title => "title",
            FontRole::Body => "body",
            FontRole::Caption => "caption",
        }
    }
}

/// The metrics travel with the colors. Without them a catalog component sizes itself from the trait's own defaults — 4px radius, 8px spacing, 14px text — which is a different design from the one the user configured, on the same screen as the bars that follow it.
#[derive(Clone, Copy, ThemeTokens)]
// Whichever of the theme's two foregrounds reads on the accent, rather than always the dark one: a light accent takes `base`, a dark one takes `text`. A component that fills with `primary` and writes with `on_primary` is otherwise unreadable on half the palettes this shell ships.
#[theme(on_primary = self.accent.most_readable(&[self.text, self.base]))]
#[theme(on_error = self.error.most_readable(&[self.text, self.base]))]
// Text size inherits, so the configured base enters the tree at the root and flows down rather than being a question each component asks. A bar that wants another size declares it over this one.
#[theme(root = Declared::default().with_font_size(self.font_size))]
pub struct NordTheme {
    /// Base corner radius the theme rounds panels and bars to (the design default; a bar's own shape can override it).
    pub radius: f32,
    /// Base gap between adjacent modules inside a bar/section (the design default; a bar's own shape can override it).
    pub spacing: f32,
    /// Base (body) font size in px. Every other text size steps off this via [`font`](Self::font), so scaling it scales all text.
    pub font_size: f32,
    /// Default size for a standalone icon (px), e.g. the OSD glyph. Bar chips derive their icon size from the bar thickness instead, so they scale with the bar.
    pub icon_size: f32,
    /// Stroke width (SVG userspace units) forced on stroke-based icon glyphs, e.g. `1.5` to thin Lucide's default `2`. `None` keeps each glyph's own stroke. `[theme] icon_stroke` overrides it.
    pub icon_stroke: Option<f32>,
    /// Per-role size/weight/italic overrides from `[theme.fonts]`, applied by [`text_over`](Self::text_over).
    pub fonts: FontsConfig,
    pub base: Color,
    pub surface: Color,
    #[token(surface_alt)]
    pub overlay: Color,
    /// Secondary text: the palette's own quiet tone, kept at its hue and moved in lightness away from the background only until it reads at 4.5:1 on `base`, `surface` and `overlay`.
    pub muted: Color,
    /// Labels and captions: the palette's own tone, kept at its hue and moved in lightness so it reads at 4.5:1 on every surface and keeps the place its design gave it between `muted` and `text` on `overlay`, or is `text` where the two are too close for a level between them.
    pub subtle: Color,
    #[token(ink)]
    pub text: Color,
    #[token(primary)]
    pub accent: Color,
    pub blue: Color,
    pub cyan: Color,
    pub teal: Color,
    pub red: Color,
    pub orange: Color,
    pub yellow: Color,
    pub green: Color,
    pub purple: Color,
    pub success: Color,
    pub warning: Color,
    /// The error ink, read as text: the palette's red moved in lightness the same way as [`muted`](Self::muted), while `red` keeps the hue as drawn.
    pub error: Color,
    pub info: Color,
    pub highlight_low: Color,
    pub highlight_med: Color,
    // The decorative hairline and the scrollbar take the palette's strongest raised tone rather than `muted`, which is text and has to read at 4.5:1.
    #[token(scrollbar, border)]
    pub highlight_high: Color,
}

/// A theme's descriptive metadata, so a theme can present itself (in a picker, logs, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeMeta {
    pub name: &'static str,
    pub author: &'static str,
    pub description: &'static str,
    pub version: &'static str,
}

/// Every palette token, in the order an export lists them — the surfaces, the inks, the hues, the semantic four, then the highlights.
///
/// One list rather than four: the scheme exporter, the IPC palette dump, `[theme.colors]`'s editor and [`NordTheme::token`] all need the same names, and each copy that existed was a place a token added to the theme could go missing from without anything failing.
pub const THEME_TOKENS: &[&str] = &[
    "base",
    "surface",
    "overlay",
    "muted",
    "subtle",
    "text",
    "accent",
    "blue",
    "cyan",
    "teal",
    "red",
    "orange",
    "yellow",
    "green",
    "purple",
    "success",
    "warning",
    "error",
    "info",
    "highlight_low",
    "highlight_med",
    "highlight_high",
];

/// The eight hues an accent is named by, in the order a picker offers them.
pub const ACCENTS: &[&str] = &[
    "blue", "cyan", "teal", "red", "orange", "yellow", "green", "purple",
];

/// The theme colors a fill or a gradient stop is picked from: the surfaces and inks, then the accents.
pub const PAINT_TOKENS: &[&str] = &[
    "base", "surface", "overlay", "muted", "text", "accent", "blue", "cyan", "teal", "red",
    "orange", "yellow", "green", "purple",
];

/// How opaque `[theme] opacity` may make the shell.
pub const OPACITY_RANGE: std::ops::RangeInclusive<f32> = 0.2..=1.0;

/// What `[theme.scale] font` and the theme popover may scale text by.
pub const FONT_SCALE_RANGE: std::ops::RangeInclusive<f32> = 0.8..=1.4;

/// The weights `[theme.fonts.<role>] weight` may name; one outside is drawn at the nearest.
pub const FONT_WEIGHT_RANGE: std::ops::RangeInclusive<u16> = 100..=900;

/// Every weight a picker offers: the hundreds across [`FONT_WEIGHT_RANGE`].
pub fn font_weights() -> impl Iterator<Item = u16> {
    FONT_WEIGHT_RANGE.step_by(100)
}

/// A color written `#rrggbb`, or `#rrggbbaa` where a translucent one means something; the one spelling every color the user types is read in.
pub fn parse_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let well_formed =
        matches!(digits.len(), 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    if well_formed {
        Color::from_hex(text)
    } else {
        None
    }
}

/// A color as `#rrggbb`, which is the only spelling `[theme.colors]` and every export file use.
pub fn hex(color: Color) -> String {
    let [r, g, b, _] = color.to_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Every built-in palette's config name, in the order a picker should offer them.
pub const BUILT_IN_THEMES: &[&str] = &[
    "nord",
    "rose-pine",
    "rose-pine-moon",
    "rose-pine-dawn",
    "catppuccin-mocha",
    "catppuccin-macchiato",
    "catppuccin-frappe",
    "catppuccin-latte",
    "gruvbox",
    "gruvbox-light",
    "tokyo-night",
    "everforest",
];

/// A theme name reduced to what identifies it, so `rose-pine`, `rose_pine` and `rosepine` are one theme and a user's separator preference never makes a name unknown.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl NordTheme {
    /// The built-in palette for `name` (see [`BUILT_IN_THEMES`]); `custom` starts from nord for config to override, `dynamic` likewise until [`Config::resolve_theme`](crate::Config::resolve_theme) substitutes the wallpaper's own palette, and a name no palette has falls back to nord — which [`ThemeConfig::check`](crate::ThemeConfig::check) reports.
    pub fn named(name: &str) -> Self {
        Self::built_in(name).unwrap_or_else(Self::nord)
    }

    /// Whether `name` selects a palette of its own rather than falling back to nord.
    pub fn has_palette(name: &str) -> bool {
        Self::built_in(name).is_some()
    }

    fn built_in(name: &str) -> Option<Self> {
        Some(match normalize(name).as_str() {
            "nord" | "custom" | "dynamic" => Self::nord(),
            "rosepine" => Self::rose_pine(),
            "rosepinemoon" => Self::rose_pine_moon(),
            "rosepinedawn" => Self::rose_pine_dawn(),
            "catppuccin" | "catppuccinmocha" => Self::catppuccin_mocha(),
            "catppuccinmacchiato" => Self::catppuccin_macchiato(),
            "catppuccinfrappe" => Self::catppuccin_frappe(),
            "catppuccinlatte" => Self::catppuccin_latte(),
            "gruvbox" | "gruvboxdark" => Self::gruvbox(),
            "gruvboxlight" => Self::gruvbox_light(),
            "tokyonight" => Self::tokyo_night(),
            "everforest" | "everforestdark" => Self::everforest(),
            _ => return None,
        })
    }

    /// The sibling of `name` in `mode`, or `name` itself when the family has no palette at that end.
    ///
    /// A light/dark switch is a *family* choice, not a recoloring: Gruvbox Light is a designed palette, and inverting Gruvbox Dark's ramp would produce something that is neither. A family with only one side — Nord, Tokyo Night, Everforest — therefore keeps what it has rather than being forced through an inversion its author never drew.
    pub fn in_mode(name: &str, mode: crate::scheme::Mode) -> &'static str {
        use crate::scheme::Mode;
        let normalized = normalize(name);
        let family: &[(&str, &str)] = &[
            ("rosepine", "rosepinedawn"),
            ("rosepinemoon", "rosepinedawn"),
            ("catppuccinmocha", "catppuccinlatte"),
            ("catppuccin", "catppuccinlatte"),
            ("catppuccinmacchiato", "catppuccinlatte"),
            ("catppuccinfrappe", "catppuccinlatte"),
            ("gruvbox", "gruvboxlight"),
            ("gruvboxdark", "gruvboxlight"),
        ];
        let sibling = match mode {
            Mode::Light => family
                .iter()
                .find(|(dark, _)| *dark == normalized)
                .map(|(_, light)| *light),
            Mode::Dark => family
                .iter()
                .find(|(_, light)| *light == normalized)
                .map(|(dark, _)| *dark),
        };
        Self::canonical(sibling.unwrap_or(&normalized))
    }

    /// A name as [`BUILT_IN_THEMES`] spells it, so [`in_mode`](Self::in_mode) hands back something a user can read and `hogar-shell scheme set` accepts — not the separator-stripped form the lookup matches on. An unknown name resolves to nord, which is where [`named`](Self::named) would send it anyway.
    fn canonical(name: &str) -> &'static str {
        let normalized = normalize(name);
        BUILT_IN_THEMES
            .iter()
            .copied()
            .find(|known| normalize(known) == normalized)
            .unwrap_or("nord")
    }

    /// Metadata for a built-in theme name (falls back to nord's).
    pub fn meta(name: &str) -> ThemeMeta {
        match normalize(name).as_str() {
            "rosepine" => ThemeMeta {
                name: "Rosé Pine",
                author: "Rosé Pine",
                description: "Soho vibes — a warm, low-contrast dark theme.",
                version: "1.0.0",
            },
            "rosepinemoon" => ThemeMeta {
                name: "Rosé Pine Moon",
                author: "Rosé Pine",
                description: "A softer, slightly brighter take on the dark theme.",
                version: "1.0.0",
            },
            "rosepinedawn" => ThemeMeta {
                name: "Rosé Pine Dawn",
                author: "Rosé Pine",
                description: "The light variant — warm parchment tones.",
                version: "1.0.0",
            },
            "catppuccin" | "catppuccinmocha" => ThemeMeta {
                name: "Catppuccin Mocha",
                author: "Catppuccin",
                description: "The darkest flavor — soothing pastels on deep violet.",
                version: "1.0.0",
            },
            "catppuccinmacchiato" => ThemeMeta {
                name: "Catppuccin Macchiato",
                author: "Catppuccin",
                description: "A medium-dark flavor, warmer than Mocha.",
                version: "1.0.0",
            },
            "catppuccinfrappe" => ThemeMeta {
                name: "Catppuccin Frappé",
                author: "Catppuccin",
                description: "The lightest dark flavor — low contrast, easy on the eyes.",
                version: "1.0.0",
            },
            "catppuccinlatte" => ThemeMeta {
                name: "Catppuccin Latte",
                author: "Catppuccin",
                description: "The light flavor — pastels on cool paper.",
                version: "1.0.0",
            },
            "gruvbox" | "gruvboxdark" => ThemeMeta {
                name: "Gruvbox Dark",
                author: "Pavel Pertsev",
                description: "Retro groove — warm, high-contrast earth tones.",
                version: "1.0.0",
            },
            "gruvboxlight" => ThemeMeta {
                name: "Gruvbox Light",
                author: "Pavel Pertsev",
                description: "The light variant — the same earth tones on cream.",
                version: "1.0.0",
            },
            "tokyonight" => ThemeMeta {
                name: "Tokyo Night",
                author: "Enkia",
                description: "A dark blue palette from a night in downtown Tokyo.",
                version: "1.0.0",
            },
            "everforest" | "everforestdark" => ThemeMeta {
                name: "Everforest",
                author: "sainnhe",
                description: "A green-based forest palette, soft and low contrast.",
                version: "1.0.0",
            },
            _ => ThemeMeta {
                name: "Nord",
                author: "Arctic Ice Studio",
                description: "An arctic, north-bluish palette.",
                version: "1.0.0",
            },
        }
    }

    /// The Nord palette (the default built-in). [`new`](Self::new) is kept as its alias.
    pub fn nord() -> Self {
        Self::new()
    }

    /// The Rosé Pine palette — its own colors and a slightly rounder, airier metric set, to show a theme carries all its design tokens.
    pub fn rose_pine() -> Self {
        Self {
            radius: 10.0,
            spacing: 8.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(25, 23, 36),
            surface: Color::from_rgb_u8(31, 29, 46),
            overlay: Color::from_rgb_u8(38, 35, 58),
            muted: Color::from_rgb_u8(141, 137, 166),
            subtle: Color::from_rgb_u8(163, 159, 190),
            text: Color::from_rgb_u8(224, 222, 244),
            accent: Color::from_rgb_u8(156, 207, 216),
            blue: Color::from_rgb_u8(49, 116, 143),
            cyan: Color::from_rgb_u8(156, 207, 216),
            teal: Color::from_rgb_u8(49, 116, 143),
            red: Color::from_rgb_u8(235, 111, 146),
            orange: Color::from_rgb_u8(246, 193, 119),
            yellow: Color::from_rgb_u8(246, 193, 119),
            green: Color::from_rgb_u8(156, 207, 216),
            purple: Color::from_rgb_u8(196, 167, 231),
            success: Color::from_rgb_u8(49, 116, 143),
            warning: Color::from_rgb_u8(246, 193, 119),
            error: Color::from_rgb_u8(235, 111, 146),
            info: Color::from_rgb_u8(49, 116, 143),
            highlight_low: Color::from_rgb_u8(33, 32, 46),
            highlight_med: Color::from_rgb_u8(64, 61, 82),
            highlight_high: Color::from_rgb_u8(82, 79, 103),
        }
    }

    /// Rosé Pine Moon — the softer, slightly brighter sibling of the dark palette; shares Rosé Pine's metrics.
    pub fn rose_pine_moon() -> Self {
        Self {
            radius: 10.0,
            spacing: 8.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(35, 33, 54),
            surface: Color::from_rgb_u8(42, 39, 63),
            overlay: Color::from_rgb_u8(57, 53, 82),
            muted: Color::from_rgb_u8(162, 158, 188),
            subtle: Color::from_rgb_u8(178, 174, 205),
            text: Color::from_rgb_u8(224, 222, 244),
            accent: Color::from_rgb_u8(156, 207, 216),
            blue: Color::from_rgb_u8(62, 143, 176),
            cyan: Color::from_rgb_u8(156, 207, 216),
            teal: Color::from_rgb_u8(62, 143, 176),
            red: Color::from_rgb_u8(235, 111, 146),
            orange: Color::from_rgb_u8(246, 193, 119),
            yellow: Color::from_rgb_u8(246, 193, 119),
            green: Color::from_rgb_u8(156, 207, 216),
            purple: Color::from_rgb_u8(196, 167, 231),
            success: Color::from_rgb_u8(62, 143, 176),
            warning: Color::from_rgb_u8(246, 193, 119),
            error: Color::from_rgb_u8(246, 121, 155),
            info: Color::from_rgb_u8(62, 143, 176),
            highlight_low: Color::from_rgb_u8(42, 40, 62),
            highlight_med: Color::from_rgb_u8(68, 65, 90),
            highlight_high: Color::from_rgb_u8(86, 82, 110),
        }
    }

    /// Rosé Pine Dawn — the light variant, warm parchment tones; shares Rosé Pine's metrics.
    pub fn rose_pine_dawn() -> Self {
        Self {
            radius: 10.0,
            spacing: 8.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(250, 244, 237),
            surface: Color::from_rgb_u8(255, 250, 243),
            overlay: Color::from_rgb_u8(242, 233, 225),
            muted: Color::from_rgb_u8(108, 103, 120),
            subtle: Color::from_rgb_u8(99, 95, 124),
            text: Color::from_rgb_u8(87, 82, 121),
            accent: Color::from_rgb_u8(86, 148, 159),
            blue: Color::from_rgb_u8(40, 105, 131),
            cyan: Color::from_rgb_u8(86, 148, 159),
            teal: Color::from_rgb_u8(40, 105, 131),
            red: Color::from_rgb_u8(180, 99, 122),
            orange: Color::from_rgb_u8(234, 157, 52),
            yellow: Color::from_rgb_u8(234, 157, 52),
            green: Color::from_rgb_u8(86, 148, 159),
            purple: Color::from_rgb_u8(144, 122, 169),
            success: Color::from_rgb_u8(40, 105, 131),
            warning: Color::from_rgb_u8(234, 157, 52),
            error: Color::from_rgb_u8(160, 81, 105),
            info: Color::from_rgb_u8(40, 105, 131),
            highlight_low: Color::from_rgb_u8(244, 237, 232),
            highlight_med: Color::from_rgb_u8(223, 218, 217),
            highlight_high: Color::from_rgb_u8(206, 202, 205),
        }
    }

    /// Catppuccin Mocha — the darkest flavor. `cyan` carries the flavor's *sky*, since the shipped default `[theme] accent = "cyan"` resolves through it; `accent` itself is *mauve*, the flavor's signature.
    pub fn catppuccin_mocha() -> Self {
        Self {
            radius: 12.0,
            spacing: 8.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(30, 30, 46),
            surface: Color::from_rgb_u8(49, 50, 68),
            overlay: Color::from_rgb_u8(69, 71, 90),
            muted: Color::from_rgb_u8(177, 181, 205),
            subtle: Color::from_rgb_u8(191, 199, 226),
            text: Color::from_rgb_u8(205, 214, 244),
            accent: Color::from_rgb_u8(203, 166, 247),
            blue: Color::from_rgb_u8(137, 180, 250),
            cyan: Color::from_rgb_u8(137, 220, 235),
            teal: Color::from_rgb_u8(148, 226, 213),
            red: Color::from_rgb_u8(243, 139, 168),
            orange: Color::from_rgb_u8(250, 179, 135),
            yellow: Color::from_rgb_u8(249, 226, 175),
            green: Color::from_rgb_u8(166, 227, 161),
            purple: Color::from_rgb_u8(203, 166, 247),
            success: Color::from_rgb_u8(166, 227, 161),
            warning: Color::from_rgb_u8(249, 226, 175),
            error: Color::from_rgb_u8(255, 152, 181),
            info: Color::from_rgb_u8(137, 180, 250),
            highlight_low: Color::from_rgb_u8(49, 50, 68),
            highlight_med: Color::from_rgb_u8(69, 71, 90),
            highlight_high: Color::from_rgb_u8(88, 91, 112),
        }
    }

    /// Catppuccin Macchiato — a step lighter than Mocha, and warmer.
    pub fn catppuccin_macchiato() -> Self {
        Self {
            base: Color::from_rgb_u8(36, 39, 58),
            surface: Color::from_rgb_u8(54, 58, 79),
            overlay: Color::from_rgb_u8(73, 77, 100),
            muted: Color::from_rgb_u8(184, 190, 218),
            subtle: Color::from_rgb_u8(193, 202, 232),
            text: Color::from_rgb_u8(202, 211, 245),
            accent: Color::from_rgb_u8(198, 160, 246),
            blue: Color::from_rgb_u8(138, 173, 244),
            cyan: Color::from_rgb_u8(145, 215, 227),
            teal: Color::from_rgb_u8(139, 213, 202),
            red: Color::from_rgb_u8(237, 135, 150),
            orange: Color::from_rgb_u8(245, 169, 127),
            yellow: Color::from_rgb_u8(238, 212, 159),
            green: Color::from_rgb_u8(166, 218, 149),
            purple: Color::from_rgb_u8(198, 160, 246),
            success: Color::from_rgb_u8(166, 218, 149),
            warning: Color::from_rgb_u8(238, 212, 159),
            error: Color::from_rgb_u8(255, 167, 179),
            info: Color::from_rgb_u8(138, 173, 244),
            highlight_low: Color::from_rgb_u8(54, 58, 79),
            highlight_med: Color::from_rgb_u8(73, 77, 100),
            highlight_high: Color::from_rgb_u8(91, 96, 120),
            ..Self::catppuccin_mocha()
        }
    }

    /// Catppuccin Frappé — the lightest of the dark flavors.
    pub fn catppuccin_frappe() -> Self {
        Self {
            base: Color::from_rgb_u8(48, 52, 70),
            surface: Color::from_rgb_u8(65, 69, 89),
            overlay: Color::from_rgb_u8(81, 87, 109),
            muted: Color::from_rgb_u8(198, 204, 234),
            // Frappé's body text reads at only 4.68:1 on `overlay`, too close to secondary text's 4.5:1 for a third level between them, so labels take the body color.
            subtle: Color::from_rgb_u8(198, 208, 245),
            text: Color::from_rgb_u8(198, 208, 245),
            accent: Color::from_rgb_u8(202, 158, 230),
            blue: Color::from_rgb_u8(140, 170, 238),
            cyan: Color::from_rgb_u8(153, 209, 219),
            teal: Color::from_rgb_u8(129, 200, 190),
            red: Color::from_rgb_u8(231, 130, 132),
            orange: Color::from_rgb_u8(239, 159, 118),
            yellow: Color::from_rgb_u8(229, 200, 144),
            green: Color::from_rgb_u8(166, 209, 137),
            purple: Color::from_rgb_u8(202, 158, 230),
            success: Color::from_rgb_u8(166, 209, 137),
            warning: Color::from_rgb_u8(229, 200, 144),
            error: Color::from_rgb_u8(255, 189, 188),
            info: Color::from_rgb_u8(140, 170, 238),
            highlight_low: Color::from_rgb_u8(65, 69, 89),
            highlight_med: Color::from_rgb_u8(81, 87, 109),
            highlight_high: Color::from_rgb_u8(98, 104, 128),
            ..Self::catppuccin_mocha()
        }
    }

    /// Catppuccin Latte — the light flavor. Its surfaces run *darker* than the base, which is how a light theme raises a panel off the page.
    pub fn catppuccin_latte() -> Self {
        Self {
            base: Color::from_rgb_u8(239, 241, 245),
            surface: Color::from_rgb_u8(230, 233, 239),
            overlay: Color::from_rgb_u8(204, 208, 218),
            muted: Color::from_rgb_u8(85, 89, 103),
            subtle: Color::from_rgb_u8(82, 84, 105),
            text: Color::from_rgb_u8(76, 79, 105),
            accent: Color::from_rgb_u8(136, 57, 239),
            blue: Color::from_rgb_u8(30, 102, 245),
            cyan: Color::from_rgb_u8(4, 165, 229),
            teal: Color::from_rgb_u8(23, 146, 153),
            red: Color::from_rgb_u8(210, 15, 57),
            orange: Color::from_rgb_u8(254, 100, 11),
            yellow: Color::from_rgb_u8(223, 142, 29),
            green: Color::from_rgb_u8(64, 160, 43),
            purple: Color::from_rgb_u8(136, 57, 239),
            success: Color::from_rgb_u8(64, 160, 43),
            warning: Color::from_rgb_u8(223, 142, 29),
            error: Color::from_rgb_u8(181, 0, 44),
            info: Color::from_rgb_u8(30, 102, 245),
            highlight_low: Color::from_rgb_u8(230, 233, 239),
            highlight_med: Color::from_rgb_u8(204, 208, 218),
            highlight_high: Color::from_rgb_u8(188, 192, 204),
            ..Self::catppuccin_mocha()
        }
    }

    /// Gruvbox Dark (medium contrast) — a boxier metric set to match the palette's retro character.
    pub fn gruvbox() -> Self {
        Self {
            radius: 4.0,
            spacing: 6.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(40, 40, 40),
            surface: Color::from_rgb_u8(60, 56, 54),
            overlay: Color::from_rgb_u8(80, 73, 69),
            muted: Color::from_rgb_u8(199, 183, 167),
            subtle: Color::from_rgb_u8(206, 191, 169),
            text: Color::from_rgb_u8(235, 219, 178),
            accent: Color::from_rgb_u8(254, 128, 25),
            blue: Color::from_rgb_u8(131, 165, 152),
            cyan: Color::from_rgb_u8(142, 192, 124),
            teal: Color::from_rgb_u8(104, 157, 106),
            red: Color::from_rgb_u8(251, 73, 52),
            orange: Color::from_rgb_u8(254, 128, 25),
            yellow: Color::from_rgb_u8(250, 189, 47),
            green: Color::from_rgb_u8(184, 187, 38),
            purple: Color::from_rgb_u8(211, 134, 155),
            success: Color::from_rgb_u8(184, 187, 38),
            warning: Color::from_rgb_u8(250, 189, 47),
            error: Color::from_rgb_u8(255, 161, 144),
            info: Color::from_rgb_u8(131, 165, 152),
            highlight_low: Color::from_rgb_u8(60, 56, 54),
            highlight_med: Color::from_rgb_u8(80, 73, 69),
            highlight_high: Color::from_rgb_u8(102, 92, 84),
        }
    }

    /// Gruvbox Light — the same earth tones inverted onto cream; its accents darken so they read on paper.
    pub fn gruvbox_light() -> Self {
        Self {
            base: Color::from_rgb_u8(251, 241, 199),
            surface: Color::from_rgb_u8(235, 219, 178),
            overlay: Color::from_rgb_u8(213, 196, 161),
            muted: Color::from_rgb_u8(94, 80, 66),
            subtle: Color::from_rgb_u8(88, 75, 65),
            text: Color::from_rgb_u8(60, 56, 54),
            accent: Color::from_rgb_u8(175, 58, 3),
            blue: Color::from_rgb_u8(7, 102, 120),
            cyan: Color::from_rgb_u8(66, 123, 88),
            teal: Color::from_rgb_u8(66, 123, 88),
            red: Color::from_rgb_u8(157, 0, 6),
            orange: Color::from_rgb_u8(175, 58, 3),
            yellow: Color::from_rgb_u8(181, 118, 20),
            green: Color::from_rgb_u8(121, 116, 14),
            purple: Color::from_rgb_u8(143, 63, 113),
            success: Color::from_rgb_u8(121, 116, 14),
            warning: Color::from_rgb_u8(181, 118, 20),
            error: Color::from_rgb_u8(157, 0, 6),
            info: Color::from_rgb_u8(7, 102, 120),
            highlight_low: Color::from_rgb_u8(235, 219, 178),
            highlight_med: Color::from_rgb_u8(213, 196, 161),
            highlight_high: Color::from_rgb_u8(189, 174, 147),
            ..Self::gruvbox()
        }
    }

    /// Tokyo Night — the "night" variant, the darkest of the family.
    pub fn tokyo_night() -> Self {
        Self {
            radius: 8.0,
            spacing: 6.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(26, 27, 38),
            surface: Color::from_rgb_u8(36, 40, 59),
            overlay: Color::from_rgb_u8(41, 46, 66),
            muted: Color::from_rgb_u8(137, 148, 193),
            subtle: Color::from_rgb_u8(180, 188, 225),
            text: Color::from_rgb_u8(192, 202, 245),
            accent: Color::from_rgb_u8(122, 162, 247),
            blue: Color::from_rgb_u8(122, 162, 247),
            cyan: Color::from_rgb_u8(125, 207, 255),
            teal: Color::from_rgb_u8(26, 188, 156),
            red: Color::from_rgb_u8(247, 118, 142),
            orange: Color::from_rgb_u8(255, 158, 100),
            yellow: Color::from_rgb_u8(224, 175, 104),
            green: Color::from_rgb_u8(158, 206, 106),
            purple: Color::from_rgb_u8(187, 154, 247),
            success: Color::from_rgb_u8(158, 206, 106),
            warning: Color::from_rgb_u8(224, 175, 104),
            error: Color::from_rgb_u8(247, 118, 142),
            info: Color::from_rgb_u8(122, 162, 247),
            highlight_low: Color::from_rgb_u8(31, 35, 53),
            highlight_med: Color::from_rgb_u8(41, 46, 66),
            highlight_high: Color::from_rgb_u8(59, 66, 97),
        }
    }

    /// Everforest (dark, medium contrast) — green-based and deliberately low contrast.
    pub fn everforest() -> Self {
        Self {
            radius: 8.0,
            spacing: 8.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(45, 53, 59),
            surface: Color::from_rgb_u8(52, 63, 68),
            overlay: Color::from_rgb_u8(61, 72, 77),
            muted: Color::from_rgb_u8(169, 183, 173),
            subtle: Color::from_rgb_u8(178, 190, 181),
            text: Color::from_rgb_u8(211, 198, 170),
            accent: Color::from_rgb_u8(167, 192, 128),
            blue: Color::from_rgb_u8(127, 187, 179),
            cyan: Color::from_rgb_u8(131, 192, 146),
            teal: Color::from_rgb_u8(131, 192, 146),
            red: Color::from_rgb_u8(230, 126, 128),
            orange: Color::from_rgb_u8(230, 152, 117),
            yellow: Color::from_rgb_u8(219, 188, 127),
            green: Color::from_rgb_u8(167, 192, 128),
            purple: Color::from_rgb_u8(214, 153, 182),
            success: Color::from_rgb_u8(167, 192, 128),
            warning: Color::from_rgb_u8(219, 188, 127),
            error: Color::from_rgb_u8(255, 150, 151),
            info: Color::from_rgb_u8(127, 187, 179),
            highlight_low: Color::from_rgb_u8(52, 63, 68),
            highlight_med: Color::from_rgb_u8(61, 72, 77),
            highlight_high: Color::from_rgb_u8(71, 82, 88),
        }
    }

    pub fn new() -> Self {
        Self {
            // Match today's defaults so no config changes look; a theme is free to round more / space wider.
            radius: 0.0,
            spacing: 6.0,
            font_size: 14.0,
            icon_size: 24.0,
            icon_stroke: None,
            fonts: FontsConfig::default(),
            base: Color::from_rgb_u8(46, 52, 64),
            surface: Color::from_rgb_u8(59, 66, 82),
            overlay: Color::from_rgb_u8(67, 76, 94),
            muted: Color::from_rgb_u8(176, 188, 211),
            subtle: Color::from_rgb_u8(216, 222, 233),
            text: Color::from_rgb_u8(236, 239, 244),
            accent: Color::from_rgb_u8(136, 192, 208),
            blue: Color::from_rgb_u8(94, 129, 172),
            cyan: Color::from_rgb_u8(136, 192, 208),
            teal: Color::from_rgb_u8(143, 188, 187),
            red: Color::from_rgb_u8(191, 97, 106),
            orange: Color::from_rgb_u8(208, 135, 112),
            yellow: Color::from_rgb_u8(235, 203, 139),
            green: Color::from_rgb_u8(163, 190, 140),
            purple: Color::from_rgb_u8(180, 142, 173),
            success: Color::from_rgb_u8(163, 190, 140),
            warning: Color::from_rgb_u8(235, 203, 139),
            error: Color::from_rgb_u8(255, 162, 169),
            info: Color::from_rgb_u8(94, 129, 172),
            highlight_low: Color::from_rgb_u8(67, 76, 94),
            highlight_med: Color::from_rgb_u8(76, 86, 106),
            highlight_high: Color::from_rgb_u8(94, 105, 128),
        }
    }

    /// Applies the configured accent to the theme's `accent` field, so everything reading `use_theme().accent` follows `[theme] accent` uniformly, not just the modules the bar resolves per-id.
    pub fn with_accent(mut self, name: &str) -> Self {
        self.accent = self.accent_by_name(name);
        self
    }

    /// A text size by semantic role, stepping off [`font_size`](Self::font_size) so a theme scales its whole type ramp from one number.
    pub fn font(&self, role: FontRole) -> f32 {
        let derived = match role {
            FontRole::Caption => self.font_size - 2.0,
            FontRole::Body => self.font_size,
            FontRole::Title => self.font_size + 1.0,
            FontRole::Display => (self.font_size * 2.4).round(),
        };
        self.fonts.spec(role).size_for(derived)
    }

    /// The role's text over `inherited`, the style the tree above a text resolves to and what `Text::declaring` hands its amendment: the role sets size, ink, weight and slant, and the tree everything else — the family its surface is set in above all.
    ///
    /// The one way to style a text, so a per-role override reaches every label instead of only the ones that remembered to ask. A call site that chains `.with_font_weight(…)` afterwards still wins, which is what keeps a deliberately bold heading bold when the body weight is lowered: that is emphasis relative to the role, not the role itself.
    pub fn text_over(
        &self,
        inherited: TextStyle,
        role: FontRole,
        paint: impl Into<telar::Paint>,
    ) -> TextStyle {
        self.text_over_at(inherited, role, paint, self.font(role))
    }

    /// [`text_over`](Self::text_over) at a size the caller decides: the role still supplies weight and slant, but not the size — a clock face scales with the surface it is drawn on, not with the body font.
    pub fn text_over_at(
        &self,
        inherited: TextStyle,
        role: FontRole,
        paint: impl Into<telar::Paint>,
        size: f32,
    ) -> TextStyle {
        let spec = self.fonts.spec(role);
        let mut style = inherited.with_font_size(size).with_color(paint);
        if let Some(weight) = spec.weight {
            style = style.with_font_weight(
                weight.clamp(*FONT_WEIGHT_RANGE.start(), *FONT_WEIGHT_RANGE.end()),
            );
        }
        if let Some(italic) = spec.italic {
            // Three-valued now, and a config that asks for upright says so rather than saying nothing.
            style = style.with_font_style(match italic {
                true => telar::FontStyle::Italic,
                false => telar::FontStyle::Normal,
            });
        }
        style
    }

    /// Overrides one palette token by name (as used in `[theme.colors]`), for config-defined custom colors; a name that is no token changes nothing, and [`ThemeConfig::check`](crate::ThemeConfig::check) reports it.
    pub fn with_color(mut self, name: &str, color: Color) -> Self {
        if let Some(token) = self.slot(name) {
            *token = color;
        }
        self
    }

    /// One token by name — the read half of [`with_color`](Self::with_color), and what lets a palette be drawn as swatches, exported, or edited from [`THEME_TOKENS`] rather than as twenty-two hardcoded fields.
    pub fn token(&self, name: &str) -> Color {
        let mut palette = *self;
        palette.slot(name).map_or(self.accent, |token| *token)
    }

    /// Every token's color in [`THEME_TOKENS`] order: what two palettes are compared by, since the metrics that travel with them are not colors.
    pub fn colors(&self) -> Vec<Color> {
        THEME_TOKENS.iter().map(|name| self.token(name)).collect()
    }

    /// Whether `name` is a token `[theme.colors]` can set.
    pub fn is_token(name: &str) -> bool {
        Self::new().slot(name).is_some()
    }

    /// The one table of token names, which [`with_color`](Self::with_color), [`token`](Self::token) and [`is_token`](Self::is_token) all read, so what can be written, what can be read and what the report accepts cannot drift apart.
    fn slot(&mut self, name: &str) -> Option<&mut Color> {
        Some(match name {
            "base" => &mut self.base,
            "surface" => &mut self.surface,
            "overlay" => &mut self.overlay,
            "muted" => &mut self.muted,
            "subtle" => &mut self.subtle,
            "text" => &mut self.text,
            "accent" => &mut self.accent,
            "blue" => &mut self.blue,
            "cyan" => &mut self.cyan,
            "teal" => &mut self.teal,
            "red" => &mut self.red,
            "orange" => &mut self.orange,
            "yellow" => &mut self.yellow,
            "green" => &mut self.green,
            "purple" => &mut self.purple,
            "success" => &mut self.success,
            "warning" => &mut self.warning,
            "error" => &mut self.error,
            "info" => &mut self.info,
            "highlight_low" => &mut self.highlight_low,
            "highlight_med" => &mut self.highlight_med,
            "highlight_high" => &mut self.highlight_high,
            _ => return None,
        })
    }

    /// The accent `name` picks, or the palette's own for a name that picks none — `""`, what a config that never set one carries, and anything [`has_accent`](Self::has_accent) turns down.
    pub fn accent_by_name(&self, name: &str) -> Color {
        self.accent_of(name).unwrap_or(self.accent)
    }

    /// Whether `name` is an accent `[theme] accent` understands: one of the eight hues, a `#rrggbb`, or empty for the palette's own.
    pub fn has_accent(name: &str) -> bool {
        name.is_empty() || Self::new().accent_of(name).is_some()
    }

    /// The color a layout or a swatch names: a hex color, else a theme token.
    pub fn paint_of(&self, token_or_hex: &str) -> Color {
        parse_hex(token_or_hex).unwrap_or_else(|| self.token(token_or_hex))
    }

    fn accent_of(&self, name: &str) -> Option<Color> {
        Some(match name {
            "blue" => self.blue,
            "cyan" => self.cyan,
            "teal" => self.teal,
            "red" => self.red,
            "orange" => self.orange,
            "yellow" => self.yellow,
            "green" => self.green,
            "purple" => self.purple,
            _ => return parse_hex(name).filter(|color| color.to_rgba8()[3] == u8::MAX),
        })
    }
}

impl Default for NordTheme {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::Path;

    use util::report::Finding;

    fn theme_section(edit: impl FnOnce(&mut crate::ThemeConfig)) -> crate::ThemeConfig {
        let mut theme = crate::ThemeConfig::default();
        edit(&mut theme);
        theme
    }

    fn keyed(findings: &[Finding]) -> Vec<String> {
        findings
            .iter()
            .map(|finding| format!("{}: {}", finding.key, finding.message.english()))
            .collect()
    }

    /// Each of these used to fall back without a word — a misspelled theme to nord, a misspelled accent to the palette's own, a misspelled `[theme.colors]` token to nothing — which looks exactly like the setting having no effect. The fallbacks stay; what changes is that each is reported, at the key that caused it.
    ///
    /// **A substitution is a warning, and a drop is an error** — the report's own rule, that a warning is something the shell did instead of what was asked. Nord in place of a theme and the palette's accent in place of an accent are the shell doing something instead; a token nothing answers to is not applied at all, so `config check` fails on it and not on the other two.
    #[test]
    fn a_substituted_theme_or_accent_is_a_warning_and_a_dropped_token_an_error() {
        let theme = theme_section(|theme| {
            theme.name = "gruvbx".to_string();
            theme.accent = "cyna".to_string();
            theme
                .colors
                .insert("bse".to_string(), "#000000".to_string());
            theme
                .colors
                .insert("base".to_string(), "#111111".to_string());
        });

        let report = theme.check(Path::new("config.toml"));

        assert_eq!(
            keyed(&report.warnings),
            [
                "theme.name: there is no theme called 'gruvbx', so the shell uses nord",
                "theme.accent: there is no accent called 'cyna', so the palette's own accent is used",
            ],
            "the two names the shell puts something of its own in place of"
        );
        assert_eq!(
            keyed(&report.errors),
            [
                "theme.colors.bse: there is no color token called 'bse', so this color is not applied"
            ],
            "and the one it drops, with nothing for the token that exists"
        );
        assert_eq!(
            NordTheme::named("gruvbx").base,
            NordTheme::nord().base,
            "the fallback itself is unchanged"
        );
    }

    /// `fallback` is only read for a `dynamic` theme, so a misspelled one would first show on a start with no wallpaper — long after the edit, and nowhere near it. Nord stands in for it, which makes it a warning like a misspelled `name`.
    #[test]
    fn a_misspelled_fallback_is_reported_whatever_the_theme_is() {
        let theme = theme_section(|theme| theme.fallback = "nrod".to_string());
        let report = theme.check(Path::new("config.toml"));

        assert!(report.errors.is_empty(), "{}", report.render());
        assert_eq!(
            report
                .warnings
                .iter()
                .map(|finding| finding.key.as_str())
                .collect::<Vec<_>>(),
            ["theme.fallback"]
        );
    }

    /// The names the shell itself offers must never be reported: every built-in palette in any spelling the lookup accepts, every token, and the eight hues plus the palette's own that the settings window's accent picker offers.
    #[test]
    fn every_name_the_shell_offers_checks_clean() {
        assert!(
            crate::ThemeConfig::default()
                .check(Path::new("config.toml"))
                .is_clean(),
            "the default `[theme]`"
        );
        for name in BUILT_IN_THEMES
            .iter()
            .chain(&["custom", "dynamic", "Rose Pine"])
        {
            assert!(NordTheme::has_palette(name), "'{name}' is a palette");
        }
        for token in THEME_TOKENS {
            assert!(NordTheme::is_token(token), "'{token}' is a token");
        }
        for accent in [
            "", "blue", "cyan", "teal", "red", "orange", "yellow", "green", "purple",
        ] {
            assert!(NordTheme::has_accent(accent), "'{accent}' is an accent");
        }
    }

    /// The color field an accent is picked with writes a `#rrggbb` as readily as a hue, so `[theme] accent` takes one: it is that color, whatever the palette.
    #[test]
    fn a_color_is_a_hash_and_six_or_eight_digits() {
        for good in ["#ff8800", "#FF8800", "#ff880080"] {
            assert!(parse_hex(good).is_some(), "{good:?}");
        }
        for bad in [
            "bad", "add", "decade", "ff8800", "#fff", "#12345", "#ff88zz", "",
        ] {
            assert!(parse_hex(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn an_accent_is_opaque_but_a_paint_may_be_translucent() {
        for refused in ["bad", "add", "decade", "#12345", "#ff880080", "surface"] {
            assert!(!NordTheme::has_accent(refused), "{refused:?}");
        }
        assert!(NordTheme::has_accent("#ff8800"));
        let theme = NordTheme::new();
        assert_eq!(theme.paint_of("#ff880080").to_rgba8()[3], 0x80);
        assert_eq!(theme.paint_of("surface"), theme.surface);
    }

    #[test]
    fn a_hex_accent_is_that_color() {
        assert!(NordTheme::has_accent("#ff8800"));
        assert!(!NordTheme::has_accent("#ff88zz"));
        let orange = Color::from_hex("#ff8800").expect("a color");
        for name in BUILT_IN_THEMES {
            assert_eq!(NordTheme::named(name).with_accent("#ff8800").accent, orange);
        }
    }

    #[test]
    fn every_finding_has_words_in_every_language_the_shell_speaks() {
        assert_eq!(
            util::report::untranslated(&crate::__rsx_i18n::CATALOG, &["finding."]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_theme_report_speaks_the_users_language() {
        let theme = theme_section(|theme| theme.name = "gruvbx".to_string());
        let message = theme.check(Path::new("config.toml")).warnings[0]
            .message
            .clone();

        assert_eq!(
            message.render_in(&telar::locale_tag!("es")),
            "no hay ningún tema llamado 'gruvbx', así que se usa nord"
        );
    }

    /// A catalog component asks the theme its questions through `ThemeTokens`, not through `NordTheme`, so a metric this shell configures has to be answerable there — otherwise a `text_field` dropped into the settings float rounds and spaces itself to telar's defaults while every bar on screen follows the theme.
    #[test]
    fn the_token_contract_answers_with_this_theme_s_own_metrics() {
        let theme = NordTheme::rose_pine();
        assert_eq!(ThemeTokens::radius(&theme), theme.radius);
        assert_eq!(ThemeTokens::spacing(&theme), theme.spacing);
        assert_eq!(
            ThemeTokens::root(&theme).font_size,
            Some(telar::TextLength::Px(theme.font_size)),
            "the configured base size reaches the document root"
        );
        assert_eq!(ThemeTokens::icon_size(&theme), theme.icon_size);
        assert_ne!(
            ThemeTokens::radius(&theme),
            4.0,
            "rose-pine rounds to 10px, so a default answer here would be silently wrong"
        );
    }

    /// Filling with `primary` and writing with `on_primary` has to stay readable on every palette, so the ink is the more contrasting of the theme's two foregrounds rather than always its `base`.
    #[test]
    fn on_primary_is_whichever_foreground_reads_on_the_accent() {
        for name in ["nord", "rose-pine-dawn", "catppuccin-latte", "gruvbox"] {
            let theme = NordTheme::named(name);
            let ink = ThemeTokens::on_primary(&theme);
            assert!(
                ink == theme.text || ink == theme.base,
                "{name}: the ink is one of the theme's own foregrounds"
            );
            assert_eq!(
                ink,
                theme.accent.most_readable(&[theme.text, theme.base]),
                "{name}: and it is the one that reads on the accent"
            );
        }
    }

    /// The two halves of the token table have to name the same tokens. A swatch drawn from a name `token` does not know reads the accent, which is a preview that quietly shows the wrong color rather than a blank — so the guard is that every name `with_color` writes, `token` reads back.
    #[test]
    fn every_token_reads_back_what_with_color_wrote() {
        let marker = Color::from_hex("#123456").expect("a hex color");
        for name in THEME_TOKENS {
            let written = NordTheme::new().with_color(name, marker);
            assert_eq!(written.token(name), marker, "token '{name}'");
        }
        assert_eq!(
            NordTheme::new().token("no-such-token"),
            NordTheme::new().accent,
            "an unknown name falls back rather than panicking a settings page"
        );
        assert_eq!(hex(marker), "#123456", "the spelling every export uses");
    }

    #[test]
    fn named_selects_a_palette_and_falls_back_to_nord() {
        assert_eq!(NordTheme::named("nord").base, NordTheme::nord().base);
        assert_eq!(
            NordTheme::named("rose-pine").base,
            NordTheme::rose_pine().base
        );
        // Rosé Pine is a different palette with its own metrics.
        assert_ne!(NordTheme::rose_pine().base, NordTheme::nord().base);
        assert_eq!(NordTheme::rose_pine().radius, 10.0);
        // Moon and Dawn are their own palettes, distinct from the main Rosé Pine, sharing its metrics.
        assert_eq!(
            NordTheme::named("rose-pine-moon").base,
            NordTheme::rose_pine_moon().base
        );
        assert_eq!(
            NordTheme::named("rose-pine-dawn").base,
            NordTheme::rose_pine_dawn().base
        );
        assert_ne!(
            NordTheme::rose_pine_moon().base,
            NordTheme::rose_pine().base
        );
        assert_ne!(
            NordTheme::rose_pine_dawn().base,
            NordTheme::rose_pine().base
        );
        assert_eq!(NordTheme::rose_pine_moon().radius, 10.0);
        assert_eq!(NordTheme::rose_pine_dawn().radius, 10.0);
        // Dawn is the light variant: a pale base under dark text (the reverse of the dark palettes).
        assert_ne!(
            NordTheme::rose_pine_dawn().base,
            NordTheme::rose_pine_dawn().text
        );
        // "custom" and unknown names both fall back to nord (custom for config to override).
        assert_eq!(NordTheme::named("custom").base, NordTheme::nord().base);
        assert_eq!(
            NordTheme::named("does-not-exist").base,
            NordTheme::nord().base
        );
        assert_eq!(NordTheme::meta("rose-pine").name, "Rosé Pine");
        assert_eq!(NordTheme::meta("rose-pine-moon").name, "Rosé Pine Moon");
        assert_eq!(NordTheme::meta("rose-pine-dawn").name, "Rosé Pine Dawn");
        assert_eq!(NordTheme::meta("whatever").name, "Nord");
    }

    #[test]
    fn separators_and_case_do_not_change_which_theme_a_name_selects() {
        for spelling in [
            "rose-pine",
            "rose_pine",
            "rosepine",
            "Rose Pine",
            "ROSE-PINE",
        ] {
            assert_eq!(
                NordTheme::named(spelling).base,
                NordTheme::rose_pine().base,
                "'{spelling}' selects Rosé Pine"
            );
        }
        assert_eq!(
            NordTheme::named("catppuccin_mocha").base,
            NordTheme::catppuccin_mocha().base
        );
        assert_eq!(
            NordTheme::named("catppuccin").base,
            NordTheme::catppuccin_mocha().base,
            "the bare family name lands on its flagship flavor"
        );
        assert_eq!(
            NordTheme::named("gruvbox-dark").base,
            NordTheme::gruvbox().base
        );
        assert_eq!(NordTheme::meta("TokyoNight").name, "Tokyo Night");
    }

    #[test]
    fn every_built_in_theme_resolves_and_is_readable() {
        let mut palettes = Vec::new();
        for name in BUILT_IN_THEMES {
            let theme = NordTheme::named(name);
            assert_ne!(
                theme.base, theme.text,
                "'{name}' must not paint text in its own background"
            );
            assert_ne!(theme.base, theme.surface, "'{name}' needs a raised surface");
            assert_ne!(
                theme.muted, theme.text,
                "'{name}' needs a de-emphasized token distinct from body text"
            );
            for (label, token) in [
                ("highlight_low", theme.highlight_low),
                ("highlight_med", theme.highlight_med),
                ("highlight_high", theme.highlight_high),
            ] {
                assert_ne!(token, theme.base, "'{name}' {label} must lift off the base");
            }
            assert!(
                theme.radius >= 0.0 && theme.spacing > 0.0,
                "'{name}' has sane metrics"
            );
            // Nord is the metadata fallback, so only the others prove they registered their own.
            if *name != "nord" {
                assert_ne!(
                    NordTheme::meta(name).name,
                    "Nord",
                    "'{name}' must carry its own metadata"
                );
            }
            palettes.push((name, theme.base));
        }
        // A copy-paste that left two flavors identical would still pass every check above.
        for (i, (name, base)) in palettes.iter().enumerate() {
            for (other, other_base) in &palettes[i + 1..] {
                assert_ne!(
                    base, other_base,
                    "'{name}' and '{other}' are the same palette"
                );
            }
        }
    }

    #[test]
    fn the_shipped_default_accent_resolves_through_every_theme() {
        // `[theme] accent` defaults to "cyan", so a theme whose `cyan` token is its background would ship a shell with an invisible accent.
        for name in BUILT_IN_THEMES {
            let theme = NordTheme::named(name).with_accent("cyan");
            assert_ne!(
                theme.accent, theme.base,
                "'{name}' accent vanishes into the bar"
            );
        }
    }

    #[test]
    fn light_themes_are_light_and_dark_ones_are_dark() {
        let luminance = |c: Color| {
            let [r, g, b, _] = c.to_rgba8();
            0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32
        };
        for light in ["rose-pine-dawn", "catppuccin-latte", "gruvbox-light"] {
            let theme = NordTheme::named(light);
            assert!(
                luminance(theme.base) > luminance(theme.text),
                "'{light}' is the light variant: dark text on a pale base"
            );
        }
        for dark in [
            "nord",
            "catppuccin-mocha",
            "gruvbox",
            "tokyo-night",
            "everforest",
        ] {
            let theme = NordTheme::named(dark);
            assert!(
                luminance(theme.base) < luminance(theme.text),
                "'{dark}' is a dark palette"
            );
        }
    }

    #[test]
    fn font_scale_steps_off_the_base_size() {
        let t = NordTheme::new();
        assert_eq!(t.font(FontRole::Body), t.font_size);
        assert_eq!(t.font(FontRole::Caption), t.font_size - 2.0);
        assert_eq!(t.font(FontRole::Title), t.font_size + 1.0);
        assert_eq!(t.font(FontRole::Display), (t.font_size * 2.4).round());
        // Scaling the base scales the whole ramp.
        let big = NordTheme {
            font_size: 20.0,
            ..NordTheme::new()
        };
        assert_eq!(big.font(FontRole::Body), 20.0);
        assert_eq!(big.font(FontRole::Display), 48.0);
    }

    /// What `theme` falls short on among what the shell draws in `muted`, `subtle`, `error` and the control boundary telar derives from `muted`: telar's own table, which judges them on `surface` and `overlay`; the two inks it knows on `base`, which the bar and every field are filled with; and `subtle`, which telar does not know, on all three, where it has to read and to stand above `muted` without standing above `text`.
    fn secondary_shortfalls(theme: NordTheme) -> Vec<String> {
        use telar::{ColorToken, ContrastLevel, ContrastUse};
        let mut shown: Vec<String> = telar::contrast_shortfalls(theme)
            .into_iter()
            .filter(|shortfall| {
                shortfall.level == ContrastLevel::Standard
                    && matches!(
                        shortfall.pair.drawn,
                        ColorToken::Muted | ColorToken::Error | ColorToken::ControlBorder
                    )
            })
            .map(|shortfall| shortfall.to_string())
            .collect();
        let minimum = ContrastUse::Text.minimum(ContrastLevel::Standard);
        for (name, ink) in [("muted", theme.muted), ("error", theme.error)] {
            let ratio = ink.contrast_ratio(theme.base);
            if ratio < minimum {
                shown.push(format!(
                    "{name} on base is {ratio:.2}:1, Text needs {minimum}:1"
                ));
            }
        }
        for (ground_name, ground) in [
            ("base", theme.base),
            ("surface", theme.surface),
            ("overlay", theme.overlay),
        ] {
            let [muted, subtle, text] =
                [theme.muted, theme.subtle, theme.text].map(|ink| ink.contrast_ratio(ground));
            if subtle < minimum {
                shown.push(format!(
                    "subtle on {ground_name} is {subtle:.2}:1, Text needs {minimum}:1"
                ));
            }
            if !(muted < subtle && subtle <= text) {
                shown.push(format!(
                    "on {ground_name}, muted {muted:.2}:1, subtle {subtle:.2}:1 and text {text:.2}:1 are out of order"
                ));
            }
        }
        shown
    }

    /// Secondary text, an error and the edge of a control at rest have to stand the minimum the accessibility audit holds a preview to against every surface they sit on, in every palette the shell ships and in whatever a wallpaper derives.
    #[test]
    fn every_palette_draws_secondary_text_errors_and_control_edges_legibly() {
        use crate::scheme::{Mode, Scheme, Variant, palette};
        let mut themes: Vec<(String, NordTheme)> = BUILT_IN_THEMES
            .iter()
            .map(|name| (name.to_string(), NordTheme::named(name)))
            .collect();
        for seed in [
            Color::from_rgb_u8(200, 90, 40),
            Color::from_rgb_u8(20, 30, 90),
            Color::from_rgb_u8(250, 245, 200),
            Color::from_rgb_u8(10, 10, 10),
        ] {
            for mode in Mode::ALL {
                for variant in Variant::ALL {
                    let scheme = Scheme {
                        source: std::path::PathBuf::new(),
                        seed: hex(seed),
                        mode,
                        variant,
                        colors: palette(seed, mode, variant),
                    };
                    let name = format!("dynamic {} {}/{}", hex(seed), mode.id(), variant.id());
                    themes.push((name, scheme.theme()));
                }
            }
        }
        let shortfalls: Vec<String> = themes
            .into_iter()
            .flat_map(|(name, theme)| {
                secondary_shortfalls(theme)
                    .into_iter()
                    .map(move |shortfall| format!("{name}: {shortfall}"))
            })
            .collect();
        assert!(shortfalls.is_empty(), "{shortfalls:#?}");
    }

    /// The decorative hairline is not the secondary ink: `muted` reads as text, and a divider or a panel's edge drawn in it would stand out as much as a caption.
    #[test]
    fn the_hairline_is_quieter_than_secondary_text() {
        for name in BUILT_IN_THEMES {
            let theme = NordTheme::named(name);
            assert!(
                ThemeTokens::border(&theme).contrast_ratio(theme.surface)
                    < theme.muted.contrast_ratio(theme.surface),
                "{name}: the hairline stands back from the surface further than secondary text does"
            );
        }
    }

    #[test]
    fn semantic_tokens_map_to_nord_palette() {
        let t = NordTheme::new();
        assert_eq!(t.success, t.green);
        assert_eq!(t.warning, t.yellow);
        assert_eq!(t.info, t.blue);
        // The catalog reads them through the ThemeTokens contract.
        assert_eq!(ThemeTokens::success(&t), t.green);
        assert_eq!(ThemeTokens::error(&t), t.error);
        assert_eq!(ThemeTokens::info(&t), t.blue);
        assert_ne!(t.highlight_low, t.highlight_med);
        assert_ne!(t.highlight_med, t.highlight_high);
    }
}
