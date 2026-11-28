#[derive(Debug, Clone)]
pub struct CommandHistory<T: Clone> {
    undo_stack: Vec<(String, T)>,
    redo_stack: Vec<(String, T)>,
    max_depth: usize,
}

impl<T: Clone> CommandHistory<T> {
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_depth: max_depth.max(10),
        }
    }

    pub fn push(&mut self, label: impl Into<String>, previous_state: T) {
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((label.into(), previous_state));
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current_state: T) -> Option<(String, T)> {
        let (label, prev) = self.undo_stack.pop()?;
        self.redo_stack.push((label.clone(), current_state));
        Some((label, prev))
    }

    pub fn redo(&mut self, current_state: T) -> Option<(String, T)> {
        let (label, next) = self.redo_stack.pop()?;
        self.undo_stack.push((label.clone(), current_state));
        Some((label, next))
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|(l, _)| l.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|(l, _)| l.as_str())
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
