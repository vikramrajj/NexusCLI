/// Hinter that predicts full commands from history using prefix matching.
///
/// When a user types a partial command, the hinter searches the history
/// for the most recent entry that starts with the same prefix and returns
/// it as an inline hint.
pub struct NexusHinter {
    history: Vec<String>,
}

impl NexusHinter {
    /// Build a hinter from a command history list (most recent last).
    pub fn from_history(history: &[String]) -> Self {
        Self {
            history: history.to_vec(),
        }
    }

    /// Return the most recent history entry that starts with `prefix`,
    /// or `None` if no match is found.
    ///
    /// Searches in reverse so the most recent match wins.
    pub fn hint(&self, prefix: &str) -> Option<String> {
        if prefix.is_empty() {
            return None;
        }
        let prefix_lower = prefix.to_lowercase();
        for entry in self.history.iter().rev() {
            if entry.to_lowercase().starts_with(&prefix_lower) {
                return Some(entry.clone());
            }
        }
        None
    }
}
