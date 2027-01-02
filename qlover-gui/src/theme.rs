//! Colors and shapes of the GUI, in light and dark.

use eframe::egui::{
    Color32, Context, CornerRadius, FontId, Margin, Stroke, TextStyle, Theme, ThemePreference,
    Visuals, vec2,
};

/// Colors of a [`Theme`] that egui has no place for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Palette {
    /// Window behind the cards.
    pub background: Color32,
    /// Cards.
    pub card: Color32,
    /// Lines in the cards, and the outline of windows.
    pub border: Color32,
    /// Outline of the cards, which their shadow sets off from the window.
    pub card_edge: Color32,
    /// Shadow of the cards.
    pub shadow: Color32,
    /// What is active: pressed keys, links and the best outline.
    pub accent: Color32,
    /// Outline of what has the keyboard focus, brighter than the accent as it is thin.
    pub focus: Color32,
    /// Text on [`accent`](Self::accent).
    pub on_accent: Color32,
    /// What the pointer is on.
    pub hover: Color32,
    /// Outline of what can be clicked or typed into.
    pub control_border: Color32,
    /// Key that is not pressed.
    pub key: Color32,
    /// Lower edge of a key that is not pressed.
    pub key_edge: Color32,
    /// Text.
    pub text: Color32,
    /// Text of less weight.
    pub weak: Color32,
    /// What works.
    pub good: Color32,
    /// What waits, and the default among keys to pick.
    pub waiting: Color32,
    /// What failed.
    pub bad: Color32,
}

/// Seconds that the pointer rests on something before its hint shows. Any would start again as long
/// as the pointer moves, and feel longer than it is.
const HINT_DELAY: f32 = 0.0;

/// Seconds that hints, lists and windows take to fade in.
const FADE: f32 = 0.06;

/// Colors on dark backgrounds.
const DARK: Palette = Palette {
    background: Color32::from_rgb(0x14, 0x16, 0x1c),
    card: Color32::from_rgb(0x1d, 0x20, 0x29),
    border: Color32::from_rgb(0x2d, 0x32, 0x3f),
    card_edge: Color32::from_rgb(0x26, 0x2a, 0x35),
    shadow: Color32::from_black_alpha(0x60),
    control_border: Color32::from_rgb(0x55, 0x5e, 0x74),
    accent: Color32::from_rgb(0x5e, 0xd3, 0xb8),
    focus: Color32::from_rgb(0x7c, 0xec, 0xd2),
    on_accent: Color32::from_rgb(0x0c, 0x24, 0x1e),
    hover: Color32::from_rgb(0x6c, 0xb8, 0xf5),
    key: Color32::from_rgb(0x2f, 0x35, 0x43),
    key_edge: Color32::from_rgb(0x21, 0x25, 0x30),
    text: Color32::from_rgb(0xe4, 0xe7, 0xee),
    weak: Color32::from_rgb(0x93, 0x9b, 0xad),
    good: Color32::from_rgb(0x7f, 0xd9, 0x8b),
    waiting: Color32::from_rgb(0xf0, 0xbd, 0x5f),
    bad: Color32::from_rgb(0xf5, 0x7f, 0x7f),
};

/// Colors on light backgrounds.
const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xf1, 0xf3, 0xf6),
    card: Color32::from_rgb(0xff, 0xff, 0xff),
    border: Color32::from_rgb(0xd9, 0xde, 0xe6),
    card_edge: Color32::from_rgb(0xe8, 0xeb, 0xf0),
    shadow: Color32::from_black_alpha(0x18),
    control_border: Color32::from_rgb(0xa9, 0xb3, 0xc3),
    accent: Color32::from_rgb(0x0c, 0x7d, 0x68),
    focus: Color32::from_rgb(0x14, 0xb3, 0x95),
    on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
    hover: Color32::from_rgb(0x1f, 0x7f, 0xd1),
    key: Color32::from_rgb(0xe6, 0xea, 0xf0),
    key_edge: Color32::from_rgb(0xc9, 0xd0, 0xdb),
    text: Color32::from_rgb(0x1e, 0x24, 0x30),
    weak: Color32::from_rgb(0x5d, 0x67, 0x79),
    good: Color32::from_rgb(0x1f, 0x7a, 0x35),
    waiting: Color32::from_rgb(0x8f, 0x5b, 0x00),
    bad: Color32::from_rgb(0xb8, 0x2c, 0x2c),
};

impl Palette {
    /// Returns the colors for dark or light [`Visuals`].
    pub(crate) fn of(visuals: &Visuals) -> Self {
        if visuals.dark_mode { DARK } else { LIGHT }
    }

    /// Returns egui's [`Visuals`] in these colors.
    fn visuals(self, mut visuals: Visuals) -> Visuals {
        visuals.panel_fill = self.background;
        visuals.window_fill = self.card;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.extreme_bg_color = self.background;
        visuals.faint_bg_color = self.background;
        visuals.weak_text_color = Some(self.weak);
        visuals.hyperlink_color = self.accent;
        visuals.error_fg_color = self.bad;
        visuals.warn_fg_color = self.waiting;
        // The accent is darker than a light card, and would weigh more on it.
        let strength = if visuals.dark_mode { 0.35 } else { 0.18 };
        visuals.selection.bg_fill = self.accent.gamma_multiply(strength);
        visuals.selection.stroke = Stroke::new(1.0, self.text);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.fg_stroke.color = self.text;
        widgets.noninteractive.bg_stroke.color = self.border;
        widgets.inactive.weak_bg_fill = self.key;
        widgets.inactive.bg_fill = self.key;
        widgets.inactive.fg_stroke.color = self.text;
        widgets.inactive.bg_stroke = Stroke::new(1.0, self.control_border);
        // The text has to stay readable on it.
        let hovered = self.card.lerp_to_gamma(self.hover, 0.2);
        widgets.hovered.weak_bg_fill = hovered;
        widgets.hovered.bg_fill = hovered;
        widgets.hovered.fg_stroke.color = self.text;
        widgets.hovered.bg_stroke = Stroke::new(1.0, self.hover);
        widgets.active.weak_bg_fill = self.card.lerp_to_gamma(self.hover, 0.3);
        widgets.active.bg_stroke = Stroke::new(1.0, self.focus);
        widgets.active.fg_stroke.color = self.text;
        widgets.open.weak_bg_fill = self.card;
        widgets.open.bg_fill = self.card;
        widgets.open.fg_stroke.color = self.text;
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(8);
        }
        visuals
    }
}

/// Applies the colors and shapes to all windows, dark or light as the system is.
pub(crate) fn apply(ctx: &Context) {
    ctx.set_theme(ThemePreference::System);
    ctx.set_visuals_of(Theme::Dark, DARK.visuals(Visuals::dark()));
    ctx.set_visuals_of(Theme::Light, LIGHT.visuals(Visuals::light()));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.interaction.tooltip_delay = HINT_DELAY;
        // It would wait for the smoothed speed of the pointer, after the pointer rests.
        style.interaction.show_tooltips_only_when_still = false;
        style.animation_time = FADE;
        style.spacing.combo_width = crate::view::widgets::DROP_DOWN_WIDTH;
        style.spacing.window_margin = Margin::same(14);
        // This padding makes buttons and text fields as high as a row, `view::ROW`.
        style.spacing.button_padding = vec2(10.0, 6.0);
        style.text_styles.extend([
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
            (TextStyle::Heading, FontId::proportional(20.0)),
        ]);
    });
}
