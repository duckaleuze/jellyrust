//! Well-known color themes, the same ones as in Jarvis. The colors are those
//! published by each project; only the sidebar of Dracula, Nord and Solarized Dark is a
//! darker shade of the background, as in their editor versions.

pub struct Preset {
    /// Stored in the settings file.
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub bg: u32,
    /// Around the page: the sidebar.
    pub chrome: u32,
    pub text: u32,
    pub accent: u32,
    pub red: u32,
    pub yellow: u32,
}

const fn p(id: &'static str, name: &'static str, dark: bool, colors: [u32; 6]) -> Preset {
    let [bg, chrome, text, accent, red, yellow] = colors;
    Preset { id, name, dark, bg, chrome, text, accent, red, yellow }
}

#[rustfmt::skip]
pub const PRESETS: &[Preset] = &[
    // id, name, dark, [bg, chrome, text, accent, red, yellow]
    // The first one is the default.
    p("dark", "Jellyrust Dark", true, [0x141922, 0x0d1117, 0xe8edf4, 0xe86a33, 0xff6b6b, 0xf2c14e]),
    p("light", "Jellyrust Light", false, [0xffffff, 0xeef1f6, 0x131a24, 0xd4561f, 0xc92a2a, 0xa86a00]),
    p("catppuccin-latte", "Catppuccin Latte", false, [0xeff1f5, 0xe6e9ef, 0x4c4f69, 0x8839ef, 0xd20f39, 0xdf8e1d]),
    p("catppuccin-frappe", "Catppuccin Frappé", true, [0x303446, 0x292c3c, 0xc6d0f5, 0xca9ee6, 0xe78284, 0xe5c890]),
    p("catppuccin-macchiato", "Catppuccin Macchiato", true, [0x24273a, 0x1e2030, 0xcad3f5, 0xc6a0f6, 0xed8796, 0xeed49f]),
    p("catppuccin-mocha", "Catppuccin Mocha", true, [0x1e1e2e, 0x181825, 0xcdd6f4, 0xcba6f7, 0xf38ba8, 0xf9e2af]),
    p("tokyo-night", "Tokyo Night", true, [0x1a1b26, 0x16161e, 0xc0caf5, 0x7aa2f7, 0xf7768e, 0xe0af68]),
    p("tokyo-storm", "Tokyo Night Storm", true, [0x24283b, 0x1f2335, 0xc0caf5, 0x7aa2f7, 0xf7768e, 0xe0af68]),
    p("tokyo-moon", "Tokyo Night Moon", true, [0x222436, 0x1e2030, 0xc8d3f5, 0x82aaff, 0xff757f, 0xffc777]),
    p("tokyo-day", "Tokyo Night Day", false, [0xe1e2e7, 0xd0d5e3, 0x3760bf, 0x2e7de9, 0xf52a65, 0x8c6c3e]),
    p("dracula", "Dracula", true, [0x282a36, 0x21222c, 0xf8f8f2, 0xbd93f9, 0xff5555, 0xf1fa8c]),
    p("solarized-dark", "Solarized Dark", true, [0x002b36, 0x00212b, 0x93a1a1, 0x268bd2, 0xdc322f, 0xb58900]),
    p("solarized-light", "Solarized Light", false, [0xfdf6e3, 0xeee8d5, 0x586e75, 0x268bd2, 0xdc322f, 0xb58900]),
    p("rose-pine", "Rosé Pine", true, [0x191724, 0x16141f, 0xe0def4, 0xc4a7e7, 0xeb6f92, 0xf6c177]),
    p("rose-pine-moon", "Rosé Pine Moon", true, [0x232136, 0x1f1d30, 0xe0def4, 0xc4a7e7, 0xeb6f92, 0xf6c177]),
    p("rose-pine-dawn", "Rosé Pine Dawn", false, [0xfaf4ed, 0xf2e9e1, 0x464261, 0x907aa9, 0xb4637a, 0xea9d34]),
    p("gruvbox-dark", "Gruvbox Dark", true, [0x282828, 0x1d2021, 0xebdbb2, 0xfe8019, 0xfb4934, 0xfabd2f]),
    p("gruvbox-light", "Gruvbox Light", false, [0xfbf1c7, 0xebdbb2, 0x3c3836, 0xaf3a03, 0x9d0006, 0xb57614]),
    p("everforest-dark", "Everforest Dark", true, [0x2d353b, 0x232a2e, 0xd3c6aa, 0xa7c080, 0xe67e80, 0xdbbc7f]),
    p("everforest-light", "Everforest Light", false, [0xfdf6e3, 0xefebd4, 0x5c6a72, 0x8da101, 0xf85552, 0xdfa000]),
    p("kanagawa-wave", "Kanagawa Wave", true, [0x1f1f28, 0x16161d, 0xdcd7ba, 0x7e9cd8, 0xe46876, 0xe6c384]),
    p("kanagawa-dragon", "Kanagawa Dragon", true, [0x181616, 0x0d0c0c, 0xc5c9c5, 0x8ba4b0, 0xc4746e, 0xc4b28a]),
    p("kanagawa-lotus", "Kanagawa Lotus", false, [0xf2ecbc, 0xd5cea3, 0x545464, 0x4d699b, 0xc84053, 0xde9800]),
    p("nord", "Nord", true, [0x2e3440, 0x272c36, 0xeceff4, 0x88c0d0, 0xbf616a, 0xebcb8b]),
];
