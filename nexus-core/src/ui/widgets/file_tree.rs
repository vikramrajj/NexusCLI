/// State for the left-pane file tree widget.
#[derive(Default)]
pub struct FileTreeState {
    /// Current selected index in the entries list.
    pub selected_index: usize,
    /// Vertical scroll offset.
    pub scroll_offset: u16,
    /// Current filter string (empty = show all).
    pub filter: String,
}

impl FileTreeState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Move selection down, clamping to the list length.
    pub fn move_down(&mut self, list_len: usize) {
        if list_len == 0 {
            return;
        }
        self.selected_index = (self.selected_index + 1).min(list_len - 1);
    }

    /// Move selection up.
    pub fn move_up(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(1);
    }
}
