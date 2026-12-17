//! Libadwaita appearance controller.
//!
//! The desktop client deliberately leaves accent colors to libadwaita/GNOME.
//! The static stylesheet only adds Kernote's card, chip, badge, and label
//! classes on top of libadwaita's named colors, so light/dark mode and the
//! system accent color update automatically.

use kernote_core::ThemePreference;
use libadwaita as adw;

const KERNOTE_CSS: &str = r#"
window, window.background { background-color: @window_bg_color; color: @window_fg_color; }
headerbar { box-shadow: none; }
.page-title { font-size: 26px; font-weight: 750; color: @window_fg_color; }
.page-subtitle { font-size: 13px; color: alpha(@window_fg_color, 0.70); }
.section-title { font-size: 16px; font-weight: 700; color: @window_fg_color; }
.dialog-title { font-size: 20px; font-weight: 750; color: @window_fg_color; }
.section-subtitle { font-size: 13px; color: alpha(@window_fg_color, 0.70); }
.hint-text { font-size: 12px; color: alpha(@window_fg_color, 0.68); }
.brand-title { font-size: 18px; font-weight: 750; letter-spacing: -0.02em; }

.card-box, .settings-row { background-color: @card_bg_color; border-radius: 20px; padding: 20px; box-shadow: 0 1px 2px rgba(0,0,0,0.10), 0 1px 3px rgba(0,0,0,0.06); }
.quick-capture { background-color: @card_bg_color; border-radius: 22px; padding: 16px 18px; box-shadow: 0 2px 6px rgba(0,0,0,0.14), 0 1px 2px rgba(0,0,0,0.08); }
.note-card { background-color: @card_bg_color; border-radius: 16px; padding: 14px; box-shadow: 0 1px 2px rgba(0,0,0,0.10), 0 1px 3px rgba(0,0,0,0.06); }
.note-card-done { background-color: alpha(@window_fg_color, 0.05); }
.note-title { font-size: 16px; font-weight: 700; color: @window_fg_color; }
.note-body { font-size: 14px; color: alpha(@window_fg_color, 0.78); }
.note-body-done { text-decoration: line-through; }
.overdue-text, .error-text, .destructive-text { color: @error_color; }
.pin-active { color: @accent_color; }
.pill { border-radius: 999px; padding: 6px 14px; }

.chip { border-radius: 999px; padding: 6px 14px; min-height: 34px; background-color: transparent; border: 1px solid alpha(@window_fg_color, 0.18); color: alpha(@window_fg_color, 0.78); font-weight: 600; }
.chip:hover { background-color: alpha(@window_fg_color, 0.08); color: @window_fg_color; }
.chip-active, .chip:checked { background-color: @accent_bg_color; color: @accent_fg_color; border-color: transparent; }
.chip-active:hover, .chip:checked:hover { background-color: @accent_bg_color; color: @accent_fg_color; }
.chip-count { background-color: alpha(currentColor, 0.16); border-radius: 999px; padding: 1px 7px; font-size: 11px; font-weight: 700; }

.badge { border-radius: 999px; padding: 3px 9px; font-size: 11px; font-weight: 650; background-color: alpha(@window_fg_color, 0.09); color: alpha(@window_fg_color, 0.78); }
.badge-date { background-color: alpha(@accent_bg_color, 0.18); color: @accent_color; }
.badge-overdue { background-color: @error_bg_color; color: @error_fg_color; }
.badge-rule { background-color: alpha(@accent_bg_color, 0.13); color: @window_fg_color; }
.label-chip { border-radius: 999px; padding: 2px 9px; font-size: 11px; font-weight: 650; background-color: alpha(@window_fg_color, 0.09); color: alpha(@window_fg_color, 0.78); }
.label-red { background-color: #ffdad6; color: #8c1d18; }
.label-orange { background-color: #ffe0c2; color: #7a3b00; }
.label-amber { background-color: #f6e2b8; color: #5c4300; }
.label-green { background-color: #c8f0d0; color: #0b5224; }
.label-teal { background-color: #c5ece8; color: #0c4f4a; }
.label-blue { background-color: #d1e4ff; color: #003258; }
.label-violet { background-color: #e9ddff; color: #381e72; }
.label-rose { background-color: #ffd9e1; color: #5e1130; }

.error-box { background-color: @error_bg_color; color: @error_fg_color; border-radius: 14px; padding: 10px 14px; font-size: 13px; font-weight: 600; }
.info-box { background-color: alpha(@accent_bg_color, 0.15); color: @window_fg_color; border-radius: 14px; padding: 12px 14px; }
.subtle-box { background-color: alpha(@window_fg_color, 0.055); border-radius: 16px; padding: 14px; }
.quick-capture textview, .quick-capture textview text, .subtle-box textview, .subtle-box textview text { background-color: transparent; color: @window_fg_color; }
.note-card .flat { padding: 2px; }
.stat-value { font-size: 24px; font-weight: 700; color: @window_fg_color; }
.stat-label { font-size: 11px; font-weight: 650; color: alpha(@window_fg_color, 0.68); }
.settings-icon { background-color: alpha(@window_fg_color, 0.08); border-radius: 999px; padding: 9px; color: alpha(@window_fg_color, 0.78); }
.settings-icon-primary { background-color: alpha(@accent_bg_color, 0.22); border-radius: 999px; padding: 9px; color: @accent_color; }

.weekday-button { min-width: 34px; min-height: 34px; padding: 0; border-radius: 999px; }
.weekday-button:checked { background-color: @accent_bg_color; color: @accent_fg_color; }
.rule-summary-key { font-size: 11px; font-weight: 700; color: alpha(@window_fg_color, 0.68); }
.rule-summary-value { font-size: 13px; color: @window_fg_color; }
.notification-unread { background-color: alpha(@window_fg_color, 0.04); }
.notification-dot { min-width: 8px; min-height: 8px; border-radius: 999px; background-color: @accent_bg_color; }
.notification-dot-read { min-width: 8px; min-height: 8px; border-radius: 999px; background-color: transparent; }
.avatar { border-radius: 999px; background-color: alpha(@accent_bg_color, 0.22); color: @accent_color; font-weight: 750; min-width: 34px; min-height: 34px; padding: 0; }
.account-avatar { font-size: 22px; }
.check-button { padding: 0; min-width: 22px; min-height: 22px; border-radius: 6px; border: 2px solid alpha(@window_fg_color, 0.45); background-color: transparent; }
.check-button-checked { background-color: @accent_bg_color; border-color: @accent_bg_color; color: @accent_fg_color; }
.completed-toggle { background-color: transparent; border: none; box-shadow: none; padding: 6px 10px; color: alpha(@window_fg_color, 0.78); }
.completed-toggle:hover { background-color: alpha(@window_fg_color, 0.08); }
"#;

#[derive(Clone)]
pub struct ThemeController {
    provider: gtk::CssProvider,
}

impl ThemeController {
    pub fn new() -> Self {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(KERNOTE_CSS);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        Self { provider }
    }

    pub fn apply(&self, theme: ThemePreference) {
        let manager = adw::StyleManager::default();
        manager.set_color_scheme(match theme {
            ThemePreference::System => adw::ColorScheme::Default,
            ThemePreference::Light => adw::ColorScheme::ForceLight,
            ThemePreference::Dark => adw::ColorScheme::ForceDark,
        });
        // Keep the provider attached (used as a lightweight handle for the
        // application lifetime); libadwaita updates named colors automatically
        // when dark mode or the system accent changes.
        let _ = &self.provider;
    }
}

impl Default for ThemeController {
    fn default() -> Self {
        Self::new()
    }
}
