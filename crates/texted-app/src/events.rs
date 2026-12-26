//! What a window tells the editor, whichever system owns it.
use crate::keys::{Key, ModifiersState, PhysicalKey};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementState {
    Pressed,
    Released,
}
#[derive(Debug)]
pub(crate) struct KeyEvent {
    pub physical: PhysicalKey,
    pub logical: Key,
    /// What the key writes, if anything.
    pub text: Option<String>,
    pub state: ElementState,
}
/// How far the content moves, right and down.
#[derive(Clone, Copy, Debug)]
pub(crate) enum WheelDelta {
    Lines(f32, f32),
    Pixels(f64, f64),
}
#[derive(Debug)]
pub(crate) enum WindowEvent {
    CloseRequested,
    DroppedFile(std::path::PathBuf),
    Focused(bool),
    CursorEntered,
    CursorLeft,
    ModifiersChanged(ModifiersState),
    Resized,
    Key(KeyEvent),
    Wheel(WheelDelta),
    /// In pixels from the window's top left corner.
    CursorMoved {
        x: f32,
        y: f32,
    },
    /// The main button.
    Button(ElementState),
    /// The secondary button, pressed.
    ContextClick,
    RedrawRequested,
}
#[derive(Debug)]
pub(crate) enum Event {
    App(crate::AppEvent),
    Window(WindowEvent),
    /// Everything that happened has been told.
    Idle,
}
