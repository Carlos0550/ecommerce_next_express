pub struct Palette {
    pub bg: &'static str,
    pub bg_elev: &'static str,
    pub bg_card: &'static str,
    pub bg_input: &'static str,
    pub border: &'static str,
    pub border_strong: &'static str,
    pub text: &'static str,
    pub text_dim: &'static str,
    pub text_muted: &'static str,
    pub accent: &'static str,
    pub accent_strong: &'static str,
    pub pink: &'static str,
    pub success: &'static str,
    pub warn: &'static str,
    pub danger: &'static str,
    pub button_text: &'static str,
}

pub const DEFAULT_PALETTE: &str = "kuromi";

pub const PALETTE_NAMES: [&str; 8] = [
    "kuromi",
    "mono",
    "blush",
    "sage",
    "ocean",
    "sunset",
    "midnight",
    "argentina",
];

pub fn is_valid_palette_name(name: &str) -> bool {
    PALETTE_NAMES.contains(&name)
}

pub fn palette(name: &str) -> &'static Palette {
    match name {
        "mono" => &MONO,
        "blush" => &BLUSH,
        "sage" => &SAGE,
        "ocean" => &OCEAN,
        "sunset" => &SUNSET,
        "midnight" => &MIDNIGHT,
        "argentina" => &ARGENTINA,
        _ => &KUROMI,
    }
}

const KUROMI: Palette = Palette {
    bg: "#0B0A0D",
    bg_elev: "#141118",
    bg_card: "#1A1620",
    bg_input: "#201B28",
    border: "rgba(214, 180, 255, 0.12)",
    border_strong: "rgba(214, 180, 255, 0.22)",
    text: "#F4EEFB",
    text_dim: "#A99BBE",
    text_muted: "#6E6380",
    accent: "#C9A4FF",
    accent_strong: "#B488FF",
    pink: "#FF9DD6",
    success: "#7EE6B8",
    warn: "#FFD37A",
    danger: "#FF8B9E",
    button_text: "#0B0A0D",
};

const MONO: Palette = Palette {
    bg: "#FAFAFA",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#F4F4F5",
    border: "rgba(15, 15, 16, 0.09)",
    border_strong: "rgba(15, 15, 16, 0.18)",
    text: "#0B0A0D",
    text_dim: "#5C5862",
    text_muted: "#9A969F",
    accent: "#0B0A0D",
    accent_strong: "#000000",
    pink: "#0B0A0D",
    success: "#116A42",
    warn: "#7A5A0B",
    danger: "#9B1C1C",
    button_text: "#FAFAFA",
};

const BLUSH: Palette = Palette {
    bg: "#FDF7F5",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#F7EDEA",
    border: "rgba(194, 88, 120, 0.14)",
    border_strong: "rgba(194, 88, 120, 0.28)",
    text: "#2A1A1F",
    text_dim: "#7A5A63",
    text_muted: "#B09098",
    accent: "#D16B86",
    accent_strong: "#B9526F",
    pink: "#E88BA4",
    success: "#4A8F6B",
    warn: "#B78A3E",
    danger: "#B94B62",
    button_text: "#FFFFFF",
};

const SAGE: Palette = Palette {
    bg: "#F7F8F4",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#EDF1E9",
    border: "rgba(74, 100, 60, 0.12)",
    border_strong: "rgba(74, 100, 60, 0.24)",
    text: "#1F2A1A",
    text_dim: "#5C6E54",
    text_muted: "#98A38D",
    accent: "#6F8E5A",
    accent_strong: "#557247",
    pink: "#C9A961",
    success: "#4F7B4D",
    warn: "#B98F35",
    danger: "#B23E3E",
    button_text: "#FFFFFF",
};

const OCEAN: Palette = Palette {
    bg: "#F4F8FA",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#E8EFF3",
    border: "rgba(36, 90, 110, 0.12)",
    border_strong: "rgba(36, 90, 110, 0.26)",
    text: "#0F2A33",
    text_dim: "#4E6A75",
    text_muted: "#9AAAB2",
    accent: "#1F87A6",
    accent_strong: "#1A6F8A",
    pink: "#4FB3CF",
    success: "#1F8F6E",
    warn: "#C49B4F",
    danger: "#C45B5B",
    button_text: "#FFFFFF",
};

const SUNSET: Palette = Palette {
    bg: "#FFF7F0",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#FBEDDE",
    border: "rgba(176, 96, 38, 0.12)",
    border_strong: "rgba(176, 96, 38, 0.24)",
    text: "#2A1810",
    text_dim: "#6B4F40",
    text_muted: "#B09584",
    accent: "#E16B3B",
    accent_strong: "#C2552A",
    pink: "#F0A35E",
    success: "#6B9050",
    warn: "#D69434",
    danger: "#C84A36",
    button_text: "#FFFFFF",
};

const MIDNIGHT: Palette = Palette {
    bg: "#07090F",
    bg_elev: "#0F1422",
    bg_card: "#141A2B",
    bg_input: "#1A2236",
    border: "rgba(112, 165, 255, 0.12)",
    border_strong: "rgba(112, 165, 255, 0.22)",
    text: "#EEF3FF",
    text_dim: "#94A6C9",
    text_muted: "#5B6A85",
    accent: "#6FA4FF",
    accent_strong: "#4D87E8",
    pink: "#4FE3D6",
    success: "#5FE3A6",
    warn: "#FFCB52",
    danger: "#FF7E7E",
    button_text: "#07090F",
};

const ARGENTINA: Palette = Palette {
    bg: "#E8F1F9",
    bg_elev: "#FFFFFF",
    bg_card: "#FFFFFF",
    bg_input: "#D9E7F2",
    border: "rgba(58, 110, 165, 0.18)",
    border_strong: "rgba(58, 110, 165, 0.32)",
    text: "#0F2A45",
    text_dim: "#4A6680",
    text_muted: "#8AA3B8",
    accent: "#3A7CB8",
    accent_strong: "#2A5F95",
    pink: "#F6B40E",
    success: "#2E8B57",
    warn: "#D69434",
    danger: "#C84A36",
    button_text: "#FFFFFF",
};
