//! Pure logic for the GPUI shell prototype: Studio theme tokens, clock
//! formatting, workspace state and live system-data parsers
//! (`live`, point 12). Kept GPUI-free so it is unit-testable
//! headless; `main.rs` is the thin GPUI view over it.

pub mod live;

/// Colours taken from the Studio Midnight sample tokens
/// (`examples/themes/midnight/theme/tokens.json`), as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub background: u32,
    pub surface: u32,
    pub surface_elevated: u32,
    pub border: u32,
    pub text: u32,
    pub text_muted: u32,
    pub primary: u32,
    pub secondary: u32,
    pub accent: u32,
    pub danger: u32,
    pub radius_medium: f32,
    pub panel_opacity: f32,
}

impl Tokens {
    pub fn midnight() -> Self {
        Self {
            background: 0x10131c,
            surface: 0x191e2b,
            surface_elevated: 0x242b3b,
            border: 0x343c50,
            text: 0xf1f1f8,
            text_muted: 0xa7aec0,
            primary: 0x9b87ff,
            secondary: 0x59d6d1,
            accent: 0xf0b66a,
            danger: 0xe47783,
            radius_medium: 10.0,
            panel_opacity: 0.94,
        }
    }

    /// Parse a `#RRGGBB` token value; anything else is rejected, never guessed.
    pub fn parse_hex(value: &str) -> Option<u32> {
        let hex = value.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok()
    }

    /// `0xRRGGBBAA` for GPUI `rgba()`, applying the panel opacity token.
    pub fn rgba(self, rgb: u32) -> u32 {
        let alpha = (self.panel_opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        (rgb << 8) | alpha
    }
}

/// Format seconds-of-day as `HH:MM:SS`, wrapping out-of-range input.
pub fn format_clock(secs_of_day: u64) -> String {
    let s = secs_of_day % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// Workspace indicator state: a fixed set of workspaces, one active.
/// In a real shell this would be fed by the compositor (niri IPC);
/// the prototype cycles locally on click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspaces {
    pub count: usize,
    pub active: usize,
}

impl Workspaces {
    pub fn new(count: usize) -> Self {
        Self {
            count: count.max(1),
            active: 0,
        }
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index < self.count && index != self.active {
            self.active = index;
            true
        } else {
            false
        }
    }

    pub fn next(&mut self) {
        self.active = (self.active + 1) % self.count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_tokens_match_sample() {
        let t = Tokens::midnight();
        assert_eq!(t.background, Tokens::parse_hex("#10131C").unwrap());
        assert_eq!(t.primary, Tokens::parse_hex("#9B87FF").unwrap());
        assert_eq!(t.accent, Tokens::parse_hex("#F0B66A").unwrap());
    }

    #[test]
    fn parse_hex_rejects_garbage() {
        for bad in ["10131C", "#10131", "#10131CC", "#GGGGGG", "", "#12 456"] {
            assert_eq!(Tokens::parse_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn rgba_applies_panel_opacity() {
        let t = Tokens::midnight();
        // 0.94 * 255 = 239.7 -> 240 = 0xF0
        assert_eq!(t.rgba(t.surface), 0x191e2bf0);
    }

    #[test]
    fn clock_formats_and_wraps() {
        assert_eq!(format_clock(0), "00:00:00");
        assert_eq!(format_clock(13 * 3600 + 5 * 60 + 9), "13:05:09");
        assert_eq!(format_clock(86_400 + 61), "00:01:01");
    }

    #[test]
    fn workspace_selection_bounds() {
        let mut ws = Workspaces::new(5);
        assert!(ws.select(3));
        assert!(!ws.select(3));
        assert!(!ws.select(5));
        assert_eq!(ws.active, 3);
        ws.next();
        assert_eq!(ws.active, 4);
        ws.next();
        assert_eq!(ws.active, 0);
        assert_eq!(Workspaces::new(0).count, 1);
    }
}
