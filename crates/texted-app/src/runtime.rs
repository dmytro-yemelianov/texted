use crate::AppEvent;
use crate::{app::App, gpu, menus, native_macos};
use std::{path::PathBuf, sync::Arc};
use winit::{event_loop::EventLoopBuilder, window::WindowBuilder};
pub fn main_entry(force_terminal: bool) {
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    let terminal = force_terminal
        || arguments.iter().any(|a| a == "--terminal")
        || arguments.first().is_some_and(|a| a == "--dump-grid");
    arguments.retain(|a| a != "--terminal");
    if terminal {
        if let Err(error) = crate::terminal::run(arguments) {
            eprintln!("Suviy: {error}");
            std::process::exit(1);
        }
        return;
    }
    let argument = arguments.first();
    match argument.map(String::as_str) {
        Some("--print-pdf") => {
            let result = if arguments.len() == 2 {
                crate::publication_print::run_helper(std::path::Path::new(&arguments[1]))
            } else {
                Err("Usage: suviy --print-pdf FILE.pdf".into())
            };
            match result {
                Ok(true) => println!("Print job submitted"),
                Ok(false) => println!("Printing cancelled"),
                Err(error) => {
                    eprintln!("Suviy: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("--version" | "-V") => {
            println!("Suviy {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--list-fonts") => {
            for family in crate::appearance::FontFamily::ALL {
                println!(
                    "{} · {}x{} · bundled",
                    family.name(),
                    family.cell().0,
                    family.cell().1
                );
            }
            for font in &crate::font_library::catalog().fonts {
                println!(
                    "{} · {} · {}x{} · UA {}/66 · {}",
                    font.id,
                    font.name,
                    font.width,
                    font.height,
                    font.ukrainian,
                    font.disabled_reason.as_deref().unwrap_or("ready")
                );
            }
            for warning in &crate::font_library::catalog().warnings {
                eprintln!("Font catalog: {warning}");
            }
            return;
        }
        Some("--help" | "-h") => {
            println!("Suviy {}\nUsage: suviy [FILE ...]\n       suviy --terminal [FILE ...]\n       suviy --version\n       suviy --list-fonts\n       suviy --print-pdf FILE.pdf\n\nOpen files as plain UTF-8 text in separate tabs. Without FILE, open an empty document.",env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    for warning in &crate::font_library::catalog().warnings {
        eprintln!("Font catalog: {warning}");
    }
    let mut event_loop = EventLoopBuilder::<AppEvent>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        // Our native menu owns shortcuts; winit's launch-time default must not replace it.
        event_loop.with_default_menu(false);
    }
    let event_loop = event_loop.build().expect("Failed to initialize event loop");
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::EventLoopWindowTargetExtMacOS;
        event_loop.set_allows_automatic_window_tabbing(false);
    }
    native_macos::install(event_loop.create_proxy())
        .expect("Could not install native document callbacks");
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Untitled - Suviy")
            .with_inner_size(winit::dpi::LogicalSize::new(980.0, 700.0))
            .build(&event_loop)
            .expect("Failed to create window"),
    );
    let renderer = match pollster::block_on(gpu::Renderer::new(window.clone())) {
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
    let app = App::new(
        window,
        renderer,
        arguments.into_iter().map(PathBuf::from).collect(),
        menus,
        event_loop.create_proxy(),
    );
    let mut app = Some(app);
    let _ = event_loop.run(move |event, target| {
        let Some(running) = app.as_mut() else {
            return;
        };
        if !running.event(event, target) {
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
