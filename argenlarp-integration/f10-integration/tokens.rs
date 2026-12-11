//! Shared native ArgenLARP tokens. No runtime libraries or renderer dependencies.
pub type Rgb = (u8, u8, u8);
pub const BACKGROUND: Rgb = (14, 18, 23);
pub const SURFACE: Rgb = (23, 29, 36);
pub const RAISED: Rgb = (31, 39, 47);
pub const WELL: Rgb = (18, 24, 30);
pub const FAINT: Rgb = (100, 121, 130);
pub const BORDER: Rgb = (49, 61, 69);
pub const TEXT: Rgb = (234, 236, 229);
pub const MUTED: Rgb = (160, 174, 178);
pub const ACCENT: Rgb = (194, 232, 112);
pub const SECONDARY: Rgb = (117, 214, 192);
pub const WARNING: Rgb = (229, 189, 114);
pub const ERROR: Rgb = (239, 126, 126);
pub const SUCCESS: Rgb = (137, 206, 155);
pub const INK: Rgb = (16, 24, 32);
pub const BODY_FACE: &str = "Segoe UI";
pub const HEAD_FACE: &str = "Bahnschrift SemiBold";
pub const CHINESE_FACE: &str = "Microsoft YaHei UI";
pub const RADIUS: f32 = 12.0;
pub const GAP: f32 = 12.0;
pub const BORDER_WIDTH: f32 = 1.0;
pub const PANEL_ENTER_MS: f32 = 250.0;
pub const PANEL_EXIT_MS: f32 = 180.0;
pub const CONTROL_MS: f32 = 160.0;
pub const SECTION_MS: f32 = 200.0;
pub const DROPDOWN_MS: f32 = 200.0;
pub const TRANSLATE: f32 = 18.0;
pub const WEIGHT_REGULAR: i32 = 400;
pub const WEIGHT_STRONG: i32 = 600;
pub const Z_STATUS: u8 = 0;
pub const Z_SETTINGS: u8 = 1;
pub const Z_MODAL: u8 = 2;

pub const fn array(c: Rgb) -> [u8; 3] {
    [c.0, c.1, c.2]
}
