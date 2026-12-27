//! Typed editing intents, independent of native events, transport and rendering.
use crate::selection::SelectionState;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
    WordLeft,
    WordRight,
    Rows(i32),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteUnit {
    Character,
    Word,
    Line,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Character,
    Word,
    Line,
}
#[derive(Debug, Clone)]
pub enum EditorCommand {
    Insert(String),
    /// One typed letter and how hurriedly it was typed.
    Write {
        text: String,
        pace: u8,
    },
    Delete {
        backward: bool,
        unit: DeleteUnit,
    },
    Move {
        motion: Motion,
        extend: bool,
        block: bool,
    },
    /// Resolved against the buffer owner's current snapshot, so queued keystrokes
    /// cannot reuse an outdated caret or selection from the window thread.
    MoveVisual {
        motion: Motion,
        extend: bool,
        config: texted_layout::ViewportConfig,
        typography: Option<crate::appearance::VectorTypography>,
    },
    /// Resolve a diary search result against the buffer owner's current text.
    SelectLiteral {
        query: String,
    },
    SelectAll,
    ClearSelection,
    ToggleBlock,
    Undo,
    Redo,
    Pointer {
        line: usize,
        col: usize,
        kind: PointerKind,
        extend: bool,
        block: bool,
    },
    Drag {
        line: usize,
        col: usize,
    },
    SelectOffsets {
        revision: u64,
        start: usize,
        end: usize,
    },
    SetSelection(SelectionState),
    /// Copies the caret's or selection's whole lines below them; the selection follows.
    DuplicateLines,
    /// Swaps the caret's or selection's whole lines with the line above or below.
    MoveLines {
        up: bool,
    },
    /// Puts the signs of a style, by its place in `suviy_hand::signs::Style::ALL`, around the
    /// selection or the word at the caret, or takes them away.
    Sign(usize),
    /// Takes every style from the selection or the stretch the caret stands in.
    ClearSigns,
    /// Removes spaces and tabs at the end of every line.
    TrimTrailingWhitespace,
}
