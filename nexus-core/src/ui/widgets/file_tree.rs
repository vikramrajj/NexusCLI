/// State for the left-pane file tree widget.
#[derive(Default)]
pub struct FileTreeState {
    /// Current selected index in the entries list.
    pub selected_index: usize,
    /// Vertical scroll offset (number of lines scrolled from top).
    pub scroll_offset: usize,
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

    /// Update scroll offset so the selected item stays visible.
    /// `visible_height` is the number of rows available in the pane.
    pub fn ensure_visible(&mut self, visible_height: usize) {
        self.scroll_offset = self.compute_scroll_offset(visible_height);
    }

    /// Pure computation of the scroll offset needed to keep the selection visible.
    pub fn compute_scroll_offset(&self, visible_height: usize) -> usize {
        if visible_height == 0 {
            return self.scroll_offset;
        }
        if self.selected_index < self.scroll_offset {
            self.selected_index
        } else if self.selected_index >= self.scroll_offset + visible_height {
            self.selected_index - visible_height + 1
        } else {
            self.scroll_offset
        }
    }
}
