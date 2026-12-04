//! The system clipboard with HTML next to the plain text, which egui's clipboard can't hold.

use eframe::egui;

/// Kept for the app's life: on X11 the copied content lives as long as its `Clipboard`.
#[derive(Default)]
pub struct RichClipboard {
    system: Option<arboard::Clipboard>,
}

impl RichClipboard {
    /// Puts `text` and `html` on the system clipboard; only `text`, through egui, when the
    /// system clipboard can't be reached.
    pub fn write(&mut self, ctx: &egui::Context, text: &str, html: Option<&str>) {
        if self.system.is_none() {
            self.system = arboard::Clipboard::new().ok();
        }

        let is_written = self.system.as_mut().is_some_and(|system| match html {
            Some(html) => system.set_html(html, Some(text)).is_ok(),
            None => system.set_text(text).is_ok(),
        });
        if !is_written {
            ctx.copy_text(text.to_owned());
        }
    }
}
