use crossterm::event::KeyCode;

/// User-facing actions derived from keyboard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    MoveDown,
    MoveUp,
    EnterDir,
    GoParent,
    QuickLook,
    Quit,
    ToggleMode,
    Noop,
}

impl KeyAction {
    /// Map a crossterm KeyCode to a KeyAction.
    pub fn from_key(key: KeyCode) -> Self {
        match key {
            KeyCode::Char('j') => KeyAction::MoveDown,
            KeyCode::Char('k') => KeyAction::MoveUp,
            KeyCode::Char('l') | KeyCode::Enter => KeyAction::EnterDir,
            KeyCode::Char('h') | KeyCode::Backspace => KeyAction::GoParent,
            KeyCode::Char(' ') => KeyAction::QuickLook,
            KeyCode::Char('q') => KeyAction::Quit,
            KeyCode::Tab => KeyAction::ToggleMode,
            _ => KeyAction::Noop,
        }
    }
}
