//! The playground's themes: editor colors and matching token colors.

use eframe::egui;
use rustext_egui::EditorTheme;
use rustext_syntax::SyntaxTheme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    Dark,
    Light,
    OrchidDark,
    OrchidLight,
}

impl ThemeChoice {
    const ALL: [ThemeChoice; 4] =
        [ThemeChoice::Dark, ThemeChoice::Light, ThemeChoice::OrchidDark, ThemeChoice::OrchidLight];

    fn label(self) -> &'static str {
        match self {
            ThemeChoice::Dark => "Dark",
            ThemeChoice::Light => "Light",
            ThemeChoice::OrchidDark => "Orchid dark",
            ThemeChoice::OrchidLight => "Orchid light",
        }
    }

    pub fn syntax_theme(self) -> SyntaxTheme {
        match self {
            ThemeChoice::Dark | ThemeChoice::OrchidDark => SyntaxTheme::dark_modern(),
            ThemeChoice::Light | ThemeChoice::OrchidLight => SyntaxTheme::light_modern(),
        }
    }

    pub fn theme(self) -> EditorTheme {
        match self {
            ThemeChoice::Dark => EditorTheme::dark(),
            ThemeChoice::Light => EditorTheme::light(),
            ThemeChoice::OrchidDark => EditorTheme::orchid_dark(),
            ThemeChoice::OrchidLight => EditorTheme::orchid_light(),
        }
    }

    pub fn combo_box(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_label("Theme").selected_text(self.label()).show_ui(ui, |ui| {
            for choice in Self::ALL {
                ui.selectable_value(self, choice, choice.label());
            }
        });
    }
}
