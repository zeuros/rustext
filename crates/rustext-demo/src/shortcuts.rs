//! The editor page's shortcuts, Sublime Text's, taken before the editor sees them.

use eframe::egui;

/// What a tab-bar or shortcut asks for.
pub enum Request {
    New,
    Open,
    OpenFolder,
    Save,
    SaveAs,
    Close(usize),
    ToggleSidebar,
    GotoFile,
    FindInFiles,
    /// Ctrl+Shift+B: the folder's or the active file's build.
    Build,
    /// F4, or Shift+F4 (`true`): the next or previous build problem, or match of Find in Files.
    StepMatch(bool),
    /// Ctrl+Shift+R: the finder over the folder's definitions.
    GotoSymbol,
    /// F12 without a language server: the definition of the word at the cursor, from the folder's.
    GoToDefinition,
}

/// What decides which shortcuts are taken.
pub struct ShortcutState {
    pub active: usize,
    /// Find in Files or the build has matches: F4 / Shift+F4 go through them.
    pub has_matches: bool,
    /// No language server answers F12 in the active tab: the folder's symbol index does.
    pub defines_without_server: bool,
}

/// The shortcuts pressed this frame, taken before the editor sees them.
pub fn shortcut_requests(ctx: &egui::Context, state: &ShortcutState) -> Vec<Request> {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    ctx.input_mut(|input| {
        let mut requests = Vec::new();
        // Ctrl+Shift+S first: Ctrl+S would match it too.
        if input.consume_shortcut(&KeyboardShortcut::new(command_shift, Key::S)) {
            requests.push(Request::SaveAs);
        }
        if input.consume_shortcut(&KeyboardShortcut::new(command_shift, Key::F)) {
            requests.push(Request::FindInFiles);
        }
        if input.consume_shortcut(&KeyboardShortcut::new(command_shift, Key::B)) {
            requests.push(Request::Build);
        }
        if input.consume_shortcut(&KeyboardShortcut::new(command_shift, Key::R)) {
            requests.push(Request::GotoSymbol);
        }
        if state.defines_without_server && input.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, Key::F12)) {
            requests.push(Request::GoToDefinition);
        }
        if state.has_matches {
            if input.consume_shortcut(&KeyboardShortcut::new(Modifiers::SHIFT, Key::F4)) {
                requests.push(Request::StepMatch(true));
            }
            if input.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, Key::F4)) {
                requests.push(Request::StepMatch(false));
            }
        }
        for (key, request) in [
            (Key::S, Request::Save),
            (Key::O, Request::Open),
            (Key::N, Request::New),
            (Key::W, Request::Close(state.active)),
            (Key::B, Request::ToggleSidebar),
            (Key::P, Request::GotoFile),
        ] {
            if input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, key)) {
                requests.push(request);
            }
        }
        requests
    })
}
