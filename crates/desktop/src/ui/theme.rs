//! Libadwaita appearance controller.
//!
//! Libadwaita owns the widget theme; we feed it the same light/dark surfaces and
//! accent ramps used by the web client through GTK named colors and a small set
//! of custom classes for cards, chips, badges, and label colors.

use std::cell::RefCell;
use std::rc::Rc;

use kernote_core::{AccentColor, ThemePreference};
use libadwaita as adw;

#[derive(Clone)]
pub struct ThemeController {
    provider: gtk::CssProvider,
    state: Rc<RefCell<ThemeState>>,
}

struct ThemeState {
    accent: AccentColor,
    dark: bool,
    theme: ThemePreference,
}

impl ThemeController {
    pub fn new() -> Self {
        let provider = gtk::CssProvider::new();
        let manager = adw::StyleManager::default();
        let controller = Self {
            provider: provider.clone(),
            state: Rc::new(RefCell::new(ThemeState {
                accent: AccentColor::Emerald,
                dark: manager.is_dark(),
                theme: ThemePreference::System,
            })),
        };
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        controller.apply_css();
        let weak = Rc::downgrade(&controller.state);
        let provider_clone = provider.clone();
        manager.connect_dark_notify(move |manager| {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().dark = manager.is_dark();
                let dark = state.borrow().dark;
                let accent = state.borrow().accent;
                provider_clone.load_from_string(&build_css(accent, dark));
            }
        });
        controller
    }

    pub fn apply(&self, theme: ThemePreference, accent: AccentColor) {
        let manager = adw::StyleManager::default();
        manager.set_color_scheme(match theme {
            ThemePreference::System => adw::ColorScheme::Default,
            ThemePreference::Light => adw::ColorScheme::ForceLight,
            ThemePreference::Dark => adw::ColorScheme::ForceDark,
        });
        let dark = manager.is_dark();
        {
            let mut state = self.state.borrow_mut();
            state.theme = theme;
            state.accent = accent;
            state.dark = dark;
        }
        self.provider.load_from_string(&build_css(accent, dark));
    }

    fn apply_css(&self) {
        let state = self.state.borrow();
        self.provider
            .load_from_string(&build_css(state.accent, state.dark));
    }
}

impl Default for ThemeController {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct Palette {
    surface: &'static str,
    surface_lowest: &'static str,
    surface_low: &'static str,
    surface_container: &'static str,
    #[allow(dead_code)]
    surface_high: &'static str,
    #[allow(dead_code)]
    surface_highest: &'static str,
    on_surface: &'static str,
    on_surface_variant: &'static str,
    outline: &'static str,
    outline_variant: &'static str,
    primary: &'static str,
    on_primary: &'static str,
    primary_container: &'static str,
    on_primary_container: &'static str,
    secondary_container: &'static str,
    on_secondary_container: &'static str,
    tertiary_container: &'static str,
    on_tertiary_container: &'static str,
    error: &'static str,
    error_container: &'static str,
    on_error_container: &'static str,
}

fn palette(accent: AccentColor, dark: bool) -> Palette {
    match (accent, dark) {
        (AccentColor::Emerald, false) => Palette {
            surface: "#f4f6f2",
            surface_lowest: "#ffffff",
            surface_low: "#edf1eb",
            surface_container: "#e5eae4",
            surface_high: "#dce3db",
            surface_highest: "#d3dbd2",
            on_surface: "#191c19",
            on_surface_variant: "#414942",
            outline: "#717970",
            outline_variant: "#c1c9bf",
            primary: "#006b52",
            on_primary: "#ffffff",
            primary_container: "#9af5d2",
            on_primary_container: "#002117",
            secondary_container: "#d5e8dc",
            on_secondary_container: "#0f1f16",
            tertiary_container: "#f6e2b8",
            on_tertiary_container: "#3f2e00",
            error: "#b3261e",
            error_container: "#f9dedc",
            on_error_container: "#410e0b",
        },
        (AccentColor::Emerald, true) => Palette {
            surface: "#0f130f",
            surface_lowest: "#171c18",
            surface_low: "#1b211c",
            surface_container: "#202621",
            surface_high: "#2a312b",
            surface_highest: "#353c36",
            on_surface: "#e1e4de",
            on_surface_variant: "#bfc9c0",
            outline: "#8a938a",
            outline_variant: "#404940",
            primary: "#7ddbb6",
            on_primary: "#003829",
            primary_container: "#00513c",
            on_primary_container: "#9cf7d4",
            secondary_container: "#33493d",
            on_secondary_container: "#d0e8d8",
            tertiary_container: "#4f3f12",
            on_tertiary_container: "#f6e2b8",
            error: "#ffb4ab",
            error_container: "#8c1d18",
            on_error_container: "#ffdad6",
        },
        (AccentColor::Blue, false) => Palette {
            surface: "#eef4fb",
            surface_lowest: "#ffffff",
            surface_low: "#e6eff8",
            surface_container: "#dde8f4",
            surface_high: "#d1dfee",
            surface_highest: "#c4d4e6",
            on_surface: "#181c21",
            on_surface_variant: "#414952",
            outline: "#707983",
            outline_variant: "#c0cad4",
            primary: "#0061a4",
            on_primary: "#ffffff",
            primary_container: "#d1e4ff",
            on_primary_container: "#001d36",
            secondary_container: "#d3e4f4",
            on_secondary_container: "#0f1f2c",
            tertiary_container: "#d3e4f4",
            on_tertiary_container: "#0f1f2c",
            error: "#b3261e",
            error_container: "#f9dedc",
            on_error_container: "#410e0b",
        },
        (AccentColor::Blue, true) => Palette {
            surface: "#0b1119",
            surface_lowest: "#121b25",
            surface_low: "#15202b",
            surface_container: "#1a2734",
            surface_high: "#243442",
            surface_highest: "#2f4150",
            on_surface: "#dfe4eb",
            on_surface_variant: "#bcc7d4",
            outline: "#87929f",
            outline_variant: "#3e4954",
            primary: "#9ccaff",
            on_primary: "#003258",
            primary_container: "#00497d",
            on_primary_container: "#d1e4ff",
            secondary_container: "#364956",
            on_secondary_container: "#d3e4f4",
            tertiary_container: "#364956",
            on_tertiary_container: "#d3e4f4",
            error: "#ffb4ab",
            error_container: "#8c1d18",
            on_error_container: "#ffdad6",
        },
        (AccentColor::Violet, false) => Palette {
            surface: "#f4effb",
            surface_lowest: "#ffffff",
            surface_low: "#ece5f7",
            surface_container: "#e3daf0",
            surface_high: "#d9cee8",
            surface_highest: "#cec1df",
            on_surface: "#1c1a21",
            on_surface_variant: "#484352",
            outline: "#78717f",
            outline_variant: "#cac2d0",
            primary: "#6750a4",
            on_primary: "#ffffff",
            primary_container: "#e9ddff",
            on_primary_container: "#22005d",
            secondary_container: "#e8def8",
            on_secondary_container: "#1d192b",
            tertiary_container: "#e8def8",
            on_tertiary_container: "#1d192b",
            error: "#b3261e",
            error_container: "#f9dedc",
            on_error_container: "#410e0b",
        },
        (AccentColor::Violet, true) => Palette {
            surface: "#110e1a",
            surface_lowest: "#18131f",
            surface_low: "#1d1828",
            surface_container: "#24202f",
            surface_high: "#2e293c",
            surface_highest: "#393448",
            on_surface: "#e6e0ec",
            on_surface_variant: "#c9c1d4",
            outline: "#938b9e",
            outline_variant: "#463f4f",
            primary: "#cfbcff",
            on_primary: "#381e72",
            primary_container: "#4f378b",
            on_primary_container: "#e9ddff",
            secondary_container: "#4a4458",
            on_secondary_container: "#e8def8",
            tertiary_container: "#4a4458",
            on_tertiary_container: "#e8def8",
            error: "#ffb4ab",
            error_container: "#8c1d18",
            on_error_container: "#ffdad6",
        },
        (AccentColor::Rose, false) => Palette {
            surface: "#fbf0f3",
            surface_lowest: "#ffffff",
            surface_low: "#f5e6ea",
            surface_container: "#eedce1",
            surface_high: "#e6d1d7",
            surface_highest: "#dcc5cc",
            on_surface: "#201a1c",
            on_surface_variant: "#514347",
            outline: "#827277",
            outline_variant: "#d4c2c7",
            primary: "#9a3f58",
            on_primary: "#ffffff",
            primary_container: "#ffd9e1",
            on_primary_container: "#3f0018",
            secondary_container: "#ffdae2",
            on_secondary_container: "#3e001b",
            tertiary_container: "#ffdae2",
            on_tertiary_container: "#3e001b",
            error: "#b3261e",
            error_container: "#f9dedc",
            on_error_container: "#410e0b",
        },
        (AccentColor::Rose, true) => Palette {
            surface: "#190e13",
            surface_lowest: "#21151a",
            surface_low: "#271a1f",
            surface_container: "#2e2026",
            surface_high: "#392a31",
            surface_highest: "#45353c",
            on_surface: "#ebe0e2",
            on_surface_variant: "#d2c2c6",
            outline: "#9c8b90",
            outline_variant: "#514145",
            primary: "#ffb1c5",
            on_primary: "#5e1130",
            primary_container: "#7c2942",
            on_primary_container: "#ffd9e1",
            secondary_container: "#5e3f46",
            on_secondary_container: "#ffdae2",
            tertiary_container: "#5e3f46",
            on_tertiary_container: "#ffdae2",
            error: "#ffb4ab",
            error_container: "#8c1d18",
            on_error_container: "#ffdad6",
        },
        (AccentColor::Amber, false) => Palette {
            surface: "#faf3e9",
            surface_lowest: "#ffffff",
            surface_low: "#f4ecdf",
            surface_container: "#ede3d4",
            surface_high: "#e4d8c6",
            surface_highest: "#dbceb9",
            on_surface: "#1f1b16",
            on_surface_variant: "#4d463c",
            outline: "#7d7568",
            outline_variant: "#cec4b6",
            primary: "#8f4e00",
            on_primary: "#ffffff",
            primary_container: "#ffdcc2",
            on_primary_container: "#2f1500",
            secondary_container: "#f4dfd1",
            on_secondary_container: "#271910",
            tertiary_container: "#f4dfd1",
            on_tertiary_container: "#271910",
            error: "#b3261e",
            error_container: "#f9dedc",
            on_error_container: "#410e0b",
        },
        (AccentColor::Amber, true) => Palette {
            surface: "#19130b",
            surface_lowest: "#211a12",
            surface_low: "#271f15",
            surface_container: "#2e251a",
            surface_high: "#392f21",
            surface_highest: "#44382a",
            on_surface: "#e9e1d7",
            on_surface_variant: "#cfc5b7",
            outline: "#998f81",
            outline_variant: "#4f463b",
            primary: "#ffb77d",
            on_primary: "#4d2600",
            primary_container: "#6d3800",
            on_primary_container: "#ffdcc2",
            secondary_container: "#5a4134",
            on_secondary_container: "#f4dfd1",
            tertiary_container: "#5a4134",
            on_tertiary_container: "#f4dfd1",
            error: "#ffb4ab",
            error_container: "#8c1d18",
            on_error_container: "#ffdad6",
        },
    }
}

fn build_css(accent: AccentColor, dark: bool) -> String {
    let p = palette(accent, dark);
    format!(
        r#"
@define-color accent_color {primary};
@define-color accent_bg_color {primary};
@define-color accent_fg_color {on_primary};
@define-color window_bg_color {surface};
@define-color window_fg_color {on_surface};
@define-color view_bg_color {surface_lowest};
@define-color view_fg_color {on_surface};
@define-color headerbar_bg_color {surface};
@define-color headerbar_fg_color {on_surface};
@define-color headerbar_backdrop_color {surface_low};
@define-color card_bg_color {surface_lowest};
@define-color card_fg_color {on_surface};
@define-color popover_bg_color {surface_lowest};
@define-color popover_fg_color {on_surface};
@define-color dialog_bg_color {surface_lowest};
@define-color dialog_fg_color {on_surface};
@define-color sidebar_bg_color {surface_low};
@define-color sidebar_fg_color {on_surface};
@define-color destructive_bg_color {error};
@define-color destructive_fg_color #ffffff;

window, window.background {{ background-color: {surface}; color: {on_surface}; }}
headerbar {{ background-color: {surface}; box-shadow: none; }}
.page-title {{ font-size: 26px; font-weight: 650; color: {on_surface}; }}
.page-subtitle {{ font-size: 13px; color: {on_surface_variant}; }}
.section-title {{ font-size: 16px; font-weight: 650; color: {on_surface}; }}
.section-subtitle {{ font-size: 13px; color: {on_surface_variant}; }}
.hint-text {{ font-size: 12px; color: {on_surface_variant}; }}
.brand-title {{ font-size: 18px; font-weight: 700; letter-spacing: -0.02em; }}
.card-box {{ background-color: {surface_lowest}; border-radius: 20px; padding: 20px; box-shadow: 0 1px 2px rgba(16,24,20,0.08), 0 1px 3px rgba(16,24,20,0.05); }}
.quick-capture {{ background-color: {surface_lowest}; border-radius: 22px; padding: 16px 18px; box-shadow: 0 2px 6px rgba(16,24,20,0.10), 0 1px 2px rgba(16,24,20,0.06); }}
.note-card {{ background-color: {surface_lowest}; border-radius: 16px; padding: 14px; box-shadow: 0 1px 2px rgba(16,24,20,0.08), 0 1px 3px rgba(16,24,20,0.05); }}
.note-card-done {{ background-color: {surface_low}; }}
.note-title {{ font-size: 16px; font-weight: 650; color: {on_surface}; }}
.note-body {{ font-size: 14px; color: {on_surface_variant}; }}
.note-body-done {{ text-decoration: line-through; }}
.overdue-text {{ color: {error}; }}
.error-text {{ color: {error}; }}
.destructive-text {{ color: {error}; }}
.pin-active {{ color: {primary}; }}
.pill {{ border-radius: 999px; padding: 6px 14px; }}
.chip {{ border-radius: 999px; padding: 6px 14px; min-height: 34px; background-color: transparent; border: 1px solid {outline_variant}; color: {on_surface_variant}; font-weight: 550; }}
.chip:hover {{ background-color: {surface_container}; color: {on_surface}; }}
.chip-active {{ background-color: {secondary_container}; color: {on_secondary_container}; border-color: transparent; }}
.chip-active:hover {{ background-color: {secondary_container}; color: {on_secondary_container}; }}
.chip-count {{ background-color: alpha(currentColor, 0.14); border-radius: 999px; padding: 1px 7px; font-size: 11px; font-weight: 700; }}
.badge {{ border-radius: 999px; padding: 3px 9px; font-size: 11px; font-weight: 600; background-color: {surface_container}; color: {on_surface_variant}; }}
.badge-date {{ background-color: {secondary_container}; color: {on_secondary_container}; }}
.badge-overdue {{ background-color: {error_container}; color: {on_error_container}; }}
.badge-rule {{ background-color: {tertiary_container}; color: {on_tertiary_container}; }}
.label-chip {{ border-radius: 999px; padding: 2px 9px; font-size: 11px; font-weight: 600; background-color: {surface_container}; color: {on_surface_variant}; }}
.label-red {{ background-color: #ffdad6; color: #8c1d18; }}
.label-orange {{ background-color: #ffe0c2; color: #7a3b00; }}
.label-amber {{ background-color: #f6e2b8; color: #5c4300; }}
.label-green {{ background-color: #c8f0d0; color: #0b5224; }}
.label-teal {{ background-color: #c5ece8; color: #0c4f4a; }}
.label-blue {{ background-color: #d1e4ff; color: #003258; }}
.label-violet {{ background-color: #e9ddff; color: #381e72; }}
.label-rose {{ background-color: #ffd9e1; color: #5e1130; }}
.pill-icon {{ background-color: {surface_container}; border-radius: 999px; padding: 8px; color: {on_surface_variant}; }}
.pill-primary {{ background-color: {primary_container}; border-radius: 999px; padding: 8px; color: {on_primary_container}; }}
.error-box {{ background-color: {error_container}; color: {on_error_container}; border-radius: 14px; padding: 10px 14px; font-size: 13px; font-weight: 550; }}
.info-box {{ background-color: {secondary_container}; color: {on_secondary_container}; border-radius: 14px; padding: 12px 14px; }}
.subtle-box {{ background-color: {surface_low}; border-radius: 16px; padding: 14px; }}
.stat-value {{ font-size: 24px; font-weight: 650; color: {on_surface}; }}
.stat-label {{ font-size: 11px; font-weight: 600; color: {on_surface_variant}; }}
.settings-row {{ background-color: {surface_lowest}; border-radius: 18px; padding: 16px 18px; box-shadow: 0 1px 2px rgba(16,24,20,0.07); }}
.settings-icon {{ background-color: {surface_container}; border-radius: 999px; padding: 9px; color: {on_surface_variant}; }}
.settings-icon-primary {{ background-color: {primary_container}; border-radius: 999px; padding: 9px; color: {on_primary_container}; }}
.accent-swatch {{ border-radius: 999px; min-width: 28px; min-height: 28px; padding: 0; border: none; }}
.accent-selected {{ box-shadow: 0 0 0 2px {surface_lowest}, 0 0 0 4px {primary}; }}
.accent-emerald {{ background: linear-gradient(135deg, #006b52 0%, #006b52 50%, #9af5d2 50%, #9af5d2 100%); }}
.accent-blue {{ background: linear-gradient(135deg, #0061a4 0%, #0061a4 50%, #d1e4ff 50%, #d1e4ff 100%); }}
.accent-violet {{ background: linear-gradient(135deg, #6750a4 0%, #6750a4 50%, #e9ddff 50%, #e9ddff 100%); }}
.accent-rose {{ background: linear-gradient(135deg, #9a3f58 0%, #9a3f58 50%, #ffd9e1 50%, #ffd9e1 100%); }}
.accent-amber {{ background: linear-gradient(135deg, #8f4e00 0%, #8f4e00 50%, #ffdcc2 50%, #ffdcc2 100%); }}
.weekday-button {{ min-width: 34px; min-height: 34px; padding: 0; border-radius: 999px; }}
.weekday-button:checked {{ background-color: {primary}; color: {on_primary}; }}
.rule-summary-key {{ font-size: 11px; font-weight: 700; color: {on_surface_variant}; }}
.rule-summary-value {{ font-size: 13px; color: {on_surface}; }}
.notification-unread {{ background-color: {surface_low}; }}
.notification-dot {{ min-width: 8px; min-height: 8px; border-radius: 999px; background-color: {primary}; }}
.notification-dot-read {{ min-width: 8px; min-height: 8px; border-radius: 999px; background-color: transparent; }}
.avatar {{ border-radius: 999px; background-color: {primary_container}; color: {on_primary_container}; font-weight: 700; min-width: 34px; min-height: 34px; padding: 0; }}
.check-button {{ padding: 0; min-width: 22px; min-height: 22px; border-radius: 6px; border: 2px solid {outline}; background-color: transparent; }}
.check-button-checked {{ background-color: {primary}; border-color: {primary}; color: {on_primary}; }}
.completed-toggle {{ background-color: transparent; border: none; box-shadow: none; padding: 6px 10px; color: {on_surface_variant}; }}
.completed-toggle:hover {{ background-color: {surface_container}; }}
"#,
        primary = p.primary,
        on_primary = p.on_primary,
        surface = p.surface,
        surface_lowest = p.surface_lowest,
        surface_low = p.surface_low,
        surface_container = p.surface_container,
        on_surface = p.on_surface,
        on_surface_variant = p.on_surface_variant,
        outline = p.outline,
        outline_variant = p.outline_variant,
        primary_container = p.primary_container,
        on_primary_container = p.on_primary_container,
        secondary_container = p.secondary_container,
        on_secondary_container = p.on_secondary_container,
        tertiary_container = p.tertiary_container,
        on_tertiary_container = p.on_tertiary_container,
        error = p.error,
        error_container = p.error_container,
        on_error_container = p.on_error_container,
    )
}
