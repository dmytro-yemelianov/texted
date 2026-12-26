//! The Mac window: winit's loop and events, handed to the editor in its own words.
use crate::{
    app::App,
    cursor_ui::Shape,
    events::{self, ElementState, Event, WheelDelta},
    gpu, keys, menus, native_macos,
    surface::{Host, PhysicalSize, SystemWindow},
    AppEvent,
};
use std::{path::PathBuf, sync::Arc};
use winit::{
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::macos::{EventLoopBuilderExtMacOS, EventLoopWindowTargetExtMacOS},
    window::{CursorIcon, Window, WindowBuilder, WindowId},
};
impl SystemWindow for Window {
    fn inner_size(&self) -> PhysicalSize {
        let size = Window::inner_size(self);
        PhysicalSize::new(size.width, size.height)
    }
    fn request_redraw(&self) {
        Window::request_redraw(self);
    }
    fn set_title(&self, title: &str) {
        Window::set_title(self, title);
    }
    fn set_visible(&self, value: bool) {
        Window::set_visible(self, value);
    }
    fn set_minimized(&self, value: bool) {
        Window::set_minimized(self, value);
    }
    fn focus_window(&self) {
        Window::focus_window(self);
    }
    fn set_cursor_visible(&self, value: bool) {
        Window::set_cursor_visible(self, value);
    }
    fn set_cursor_shape(&self, value: Shape) {
        self.set_cursor_icon(match value {
            Shape::Arrow => CursorIcon::Default,
            Shape::Text => CursorIcon::Text,
            Shape::Pointer => CursorIcon::Pointer,
            Shape::Grab => CursorIcon::Grab,
            Shape::Grabbing => CursorIcon::Grabbing,
        });
    }
}
fn state(state: winit::event::ElementState) -> ElementState {
    match state {
        winit::event::ElementState::Pressed => ElementState::Pressed,
        winit::event::ElementState::Released => ElementState::Released,
    }
}
fn modifiers(state: winit::keyboard::ModifiersState) -> keys::ModifiersState {
    let mut result = keys::ModifiersState::empty();
    for (held, key) in [
        (state.shift_key(), keys::ModifiersState::SHIFT),
        (state.control_key(), keys::ModifiersState::CONTROL),
        (state.alt_key(), keys::ModifiersState::ALT),
        (state.super_key(), keys::ModifiersState::SUPER),
    ] {
        if held {
            result |= key;
        }
    }
    result
}
fn translate(event: winit::event::Event<AppEvent>, window: WindowId) -> Option<Event> {
    match event {
        winit::event::Event::UserEvent(event) => Some(Event::App(event)),
        winit::event::Event::AboutToWait => Some(Event::Idle),
        winit::event::Event::WindowEvent { window_id, event } if window_id == window => {
            window_event(event).map(Event::Window)
        }
        _ => None,
    }
}
fn window_event(event: WindowEvent) -> Option<events::WindowEvent> {
    use events::WindowEvent as Own;
    Some(match event {
        WindowEvent::CloseRequested => Own::CloseRequested,
        WindowEvent::DroppedFile(path) => Own::DroppedFile(path),
        WindowEvent::Focused(focused) => Own::Focused(focused),
        WindowEvent::CursorEntered { .. } => Own::CursorEntered,
        WindowEvent::CursorLeft { .. } => Own::CursorLeft,
        WindowEvent::ModifiersChanged(held) => Own::ModifiersChanged(modifiers(held.state())),
        WindowEvent::Resized(_) => Own::Resized,
        WindowEvent::KeyboardInput { event, .. } => Own::Key(events::KeyEvent {
            physical: event.physical_key.into(),
            logical: event.logical_key.into(),
            text: event.text.map(|text| text.to_string()),
            state: state(event.state),
        }),
        WindowEvent::MouseWheel { delta, .. } => Own::Wheel(match delta {
            MouseScrollDelta::LineDelta(x, y) => WheelDelta::Lines(x, y),
            MouseScrollDelta::PixelDelta(p) => WheelDelta::Pixels(p.x, p.y),
        }),
        WindowEvent::CursorMoved { position, .. } => Own::CursorMoved {
            x: position.x as f32,
            y: position.y as f32,
        },
        WindowEvent::MouseInput {
            state: pressed,
            button: MouseButton::Left,
            ..
        } => Own::Button(state(pressed)),
        WindowEvent::MouseInput {
            state: winit::event::ElementState::Pressed,
            button: MouseButton::Right,
            ..
        } => Own::ContextClick,
        WindowEvent::RedrawRequested => Own::RedrawRequested,
        _ => return None,
    })
}
/// Opens the window and edits until it closes.
pub(crate) fn run(files: Vec<PathBuf>) {
    let mut event_loop = EventLoopBuilder::<AppEvent>::with_user_event();
    // Our native menu owns shortcuts; winit's launch-time default must not replace it.
    event_loop.with_default_menu(false);
    let event_loop = event_loop.build().expect("Failed to initialize event loop");
    event_loop.set_allows_automatic_window_tabbing(false);
    native_macos::install(event_loop.create_proxy())
        .expect("Could not install native document callbacks");
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Untitled - Suviy")
            .with_inner_size(winit::dpi::LogicalSize::new(980.0, 700.0))
            .build(&event_loop)
            .expect("Failed to create window"),
    );
    let renderer = match pollster::block_on(gpu::Renderer::new(
        window.clone(),
        SystemWindow::inner_size(&*window),
    )) {
        Ok(renderer) => renderer,
        Err(error) => {
            eprintln!("{error}");
            rfd::MessageDialog::new()
                .set_title("Suviy GPU initialization failed")
                .set_description(&error)
                .set_level(rfd::MessageLevel::Error)
                .show();
            return;
        }
    };
    let menus = menus::NativeMenus::new(event_loop.create_proxy()).expect("Could not create menus");
    if let Some(path) = crate::hands::library::default_path() {
        crate::hands::library::watch(path);
    }
    // EventLoopProxy is safe to notify after the loop stops; Window's macOS
    // request_redraw dispatches synchronously and cannot be called by joined workers.
    let proxy = std::sync::Mutex::new(event_loop.create_proxy());
    let wake: crate::Wake = Arc::new(move || {
        let _ = proxy
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .send_event(AppEvent::Wake);
    });
    let id = window.id();
    let app = App::new(Host::native(window), renderer, files, Some(menus), wake);
    let mut app = Some(app);
    let _ = event_loop.run(move |event, target| {
        let Some(running) = app.as_mut() else {
            return;
        };
        target.set_control_flow(ControlFlow::WaitUntil(running.next_call()));
        let Some(event) = translate(event, id) else {
            return;
        };
        if !running.event(event) {
            return;
        }
        if let Some(error) = running.render_failure().filter(|_| running.keeps_tabs()) {
            rfd::MessageDialog::new()
                .set_title("Сувій довелося закрити")
                .set_description(format!(
                    "Помилка відображення: {error}.\n\nВкладки й незбережений текст збережено. Вони відкриються під час наступного запуску."
                ))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
        if native_macos::terminate_pending() {
            // AppKit ends the process without unwinding this loop, and stopping the loop
            // would cancel the logout, so clean up here and let AppKit finish.
            app = None;
            native_macos::accept_terminate();
        } else {
            target.exit();
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard as system;
    #[test]
    fn keys_keep_their_meaning_and_unknown_ones_are_not_mistaken() {
        let key = |key: system::Key| keys::Key::from(key);
        assert_eq!(
            key(system::Key::Named(system::NamedKey::F12)),
            keys::Key::Named(keys::NamedKey::F12)
        );
        assert_eq!(
            key(system::Key::Character("ї".into())),
            keys::Key::Character("ї".into())
        );
        assert_eq!(
            key(system::Key::Named(system::NamedKey::Space)),
            keys::Key::Character(" ".into())
        );
        assert_eq!(
            key(system::Key::Named(system::NamedKey::Fn)),
            keys::Key::Unidentified
        );
        let physical = |code| keys::PhysicalKey::from(system::PhysicalKey::Code(code));
        assert_eq!(
            physical(system::KeyCode::KeyJ),
            keys::PhysicalKey::Code(keys::KeyCode::KeyJ)
        );
        assert_eq!(
            physical(system::KeyCode::Fn),
            keys::PhysicalKey::Unidentified
        );
    }
    #[test]
    fn held_modifiers_translate_one_by_one() {
        use system::ModifiersState as S;
        assert_eq!(
            modifiers(S::SHIFT | S::SUPER),
            keys::ModifiersState::SHIFT | keys::ModifiersState::SUPER
        );
        assert_eq!(modifiers(S::CONTROL), keys::ModifiersState::CONTROL);
        assert_eq!(modifiers(S::ALT), keys::ModifiersState::ALT);
    }
    #[test]
    fn the_mouse_reaches_the_editor_with_its_distances_and_buttons() {
        use events::WindowEvent as Own;
        use winit::event::{ElementState as Press, TouchPhase};
        // Safety: the id is only carried through; no device is asked for.
        let device_id = unsafe { winit::event::DeviceId::dummy() };
        let wheel = |delta| {
            window_event(WindowEvent::MouseWheel {
                device_id,
                delta,
                phase: TouchPhase::Moved,
            })
        };
        assert!(matches!(
            wheel(MouseScrollDelta::LineDelta(1., -2.)),
            Some(Own::Wheel(WheelDelta::Lines(x, y))) if (x, y) == (1., -2.)
        ));
        assert!(matches!(
            wheel(MouseScrollDelta::PixelDelta((3., -40.).into())),
            Some(Own::Wheel(WheelDelta::Pixels(x, y))) if (x, y) == (3., -40.)
        ));
        let moved = window_event(WindowEvent::CursorMoved {
            device_id,
            position: (12., 34.).into(),
        });
        assert!(matches!(moved, Some(Own::CursorMoved { x, y }) if (x, y) == (12., 34.)));
        let button = |button, state| {
            window_event(WindowEvent::MouseInput {
                device_id,
                state,
                button,
            })
        };
        assert!(matches!(
            button(MouseButton::Left, Press::Released),
            Some(Own::Button(ElementState::Released))
        ));
        assert!(matches!(
            button(MouseButton::Right, Press::Pressed),
            Some(Own::ContextClick)
        ));
        assert!(button(MouseButton::Right, Press::Released).is_none());
        assert!(button(MouseButton::Middle, Press::Pressed).is_none());
    }
}
