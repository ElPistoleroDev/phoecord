//! 5.4.3: what our themes make of the greys in [`crate::colors`], out of their `[colors]` in
//! `themes/*.toml` (a test compares the two; the licences are named there). Only a quieter text that is hard to
//! read there is lighter here, by [`crate::colors::readable`]: Midnight's, `#576175` in the file.
//!
//! Only dark themes with an opaque background: the others draw a picture behind Discord, which
//! is not there on Android, or need Discord's light theme.

/// A theme by the name of its file.
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    /// In the order of [`crate::colors::GREYS`], `0xRRGGBB`.
    pub colors: [u32; 6],
}

const fn theme(id: &'static str, name: &'static str, colors: [u32; 6]) -> Theme {
    Theme { id, name, colors }
}

#[rustfmt::skip]
pub const THEMES: [Theme; 7] = [
    theme("midnight", "Midnight", [0x16_181d, 0x16_181d, 0x16_181d, 0x1c_1f26, 0x9f_acc6, 0x75_8199]),
    theme("catppuccin-mocha", "Catppuccin Mocha", [0x18_1825, 0x1e_1e2e, 0x1e_1e2e, 0x1e_1e2e, 0xcd_d6f4, 0xba_c2de]),
    theme("catppuccin-macchiato", "Catppuccin Macchiato", [0x1e_2030, 0x24_273a, 0x24_273a, 0x24_273a, 0xca_d3f5, 0xb8_c0e0]),
    theme("catppuccin-frappe", "Catppuccin Frappé", [0x29_2c3c, 0x30_3446, 0x30_3446, 0x30_3446, 0xc6_d0f5, 0xb5_bfe2]),
    theme("system24", "system24", [0x14_1414, 0x14_1414, 0x14_1414, 0x1d_1d1d, 0xce_cece, 0x80_8080]),
    theme("modern-glass", "Modern Glass", [0x1d_1d1d, 0x1d_1d1d, 0x1d_1d1d, 0x2f_2f31, 0xff_ffff, 0xbd_bdbd]),
    theme("high-contrast", "High Contrast", [0x00_0000, 0x00_0000, 0x00_0000, 0x00_0000, 0xff_ffff, 0xd0_d0d0]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::{from_hsl, readable};

    /// The tokens [`crate::colors::GREYS`] stand for.
    const TOKENS: [&str; 6] = [
        "background-base-lowest",
        "background-base-lower",
        "background-base-low",
        "background-surface-high",
        "text-strong",
        "text-subtle",
    ];

    /// `"…"` behind `key =` in a theme's file.
    fn text<'t>(toml: &'t str, key: &str) -> &'t str {
        let line = |line: &&str| line.split_once('=').is_some_and(|(k, _)| k.trim() == key);
        let line = toml.lines().find(line).expect(key);
        line.split('"').nth(1).expect(key)
    }

    /// `#rrggbb`, `hsl(h, s%, l%)` or `hsla(h, s%, l%, 1)`; anything see-through is refused.
    fn color(text: &str) -> u32 {
        if let Some(hex) = text.strip_prefix('#') {
            assert_eq!(hex.len(), 6, "{text}");
            return u32::from_str_radix(hex, 16).unwrap();
        }
        let inside = text.split(['(', ')']).nth(1).expect(text);
        let numbers = inside.split(',').map(|n| n.trim().trim_end_matches('%'));
        let numbers: Vec<f32> = numbers.map(|n| n.parse().unwrap()).collect();
        assert!(text.starts_with("hsl") && numbers.get(3).is_none_or(|a| *a == 1.0));
        from_hsl(numbers[0] / 360.0, numbers[1] / 100.0, numbers[2] / 100.0)
    }

    #[test]
    fn the_table_is_what_the_files_say_or_lightened_to_be_read() {
        for theme in THEMES {
            let path = format!(
                "{}/../../themes/{}.toml",
                env!("CARGO_MANIFEST_DIR"),
                theme.id
            );
            let toml = std::fs::read_to_string(&path).expect(&path);
            assert_eq!(text(&toml, "name"), theme.name);
            let mut colors = TOKENS.map(|token| color(text(&toml, token)));
            colors[5] = readable(colors);
            assert_eq!(
                colors.map(|c| format!("{c:06x}")),
                theme.colors.map(|c| format!("{c:06x}")),
                "{}",
                theme.id
            );
        }
    }
}
