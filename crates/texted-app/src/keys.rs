//! The keys the editor knows, named by the W3C UI Events standard.
//! Each system's shell translates its own keys into these.
use std::ops::{BitOr, BitOrAssign};
/// Declares a set of keys and, on the Mac, their translation from winit's.
macro_rules! keys {
    ($(#[$note:meta])* $name:ident: $($key:ident)+) => {
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($key,)+
        }
        #[cfg(target_os = "macos")]
        impl $name {
            fn known(key: winit::keyboard::$name) -> Option<Self> {
                match key {
                    $(winit::keyboard::$name::$key => Some(Self::$key),)+
                    _ => None,
                }
            }
        }
    };
}
keys! {
    /// What a key without a character means.
    NamedKey: ArrowDown ArrowLeft ArrowRight ArrowUp Backspace ContextMenu Delete End Enter Escape F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Home Insert PageDown PageUp Tab
}
keys! {
    /// Where a key sits on a US keyboard, whatever the layout writes.
    KeyCode: KeyA KeyB KeyC KeyD KeyE KeyF KeyG KeyH KeyI KeyJ KeyK KeyL KeyM KeyN KeyO KeyP KeyQ KeyR KeyS KeyT KeyU KeyV KeyW KeyX KeyY KeyZ ArrowDown ArrowUp Backspace BracketLeft BracketRight Backslash Comma Delete Digit0 End Enter Equal Escape F6 F7 F12 Home Minus Numpad0 NumpadAdd NumpadSubtract PageDown PageUp Tab
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Named(NamedKey),
    Character(String),
    Unidentified,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysicalKey {
    Code(KeyCode),
    Unidentified,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ModifiersState(u8);
impl ModifiersState {
    pub const SHIFT: Self = Self(1);
    pub const CONTROL: Self = Self(2);
    pub const ALT: Self = Self(4);
    pub const SUPER: Self = Self(8);
    pub const fn empty() -> Self {
        Self(0)
    }
    fn holds(self, key: Self) -> bool {
        self.0 & key.0 != 0
    }
    pub fn shift_key(self) -> bool {
        self.holds(Self::SHIFT)
    }
    pub fn control_key(self) -> bool {
        self.holds(Self::CONTROL)
    }
    pub fn alt_key(self) -> bool {
        self.holds(Self::ALT)
    }
    pub fn super_key(self) -> bool {
        self.holds(Self::SUPER)
    }
}
impl BitOr for ModifiersState {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
impl BitOrAssign for ModifiersState {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}
#[cfg(target_os = "macos")]
impl From<winit::keyboard::Key> for Key {
    fn from(key: winit::keyboard::Key) -> Self {
        match key {
            // The space writes a character, as terminals already report it.
            winit::keyboard::Key::Named(winit::keyboard::NamedKey::Space) => {
                Self::Character(" ".into())
            }
            winit::keyboard::Key::Named(key) => {
                NamedKey::known(key).map_or(Self::Unidentified, Self::Named)
            }
            winit::keyboard::Key::Character(text) => Self::Character(text.to_string()),
            _ => Self::Unidentified,
        }
    }
}
#[cfg(target_os = "macos")]
impl From<winit::keyboard::PhysicalKey> for PhysicalKey {
    fn from(key: winit::keyboard::PhysicalKey) -> Self {
        match key {
            winit::keyboard::PhysicalKey::Code(key) => {
                KeyCode::known(key).map_or(Self::Unidentified, Self::Code)
            }
            _ => Self::Unidentified,
        }
    }
}
