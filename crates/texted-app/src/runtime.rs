//! The command line: files to open, helpers and the choice between window and terminal.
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
    let files = arguments
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect();
    #[cfg(target_os = "macos")]
    crate::native_window::run(files);
    #[cfg(not(target_os = "macos"))]
    {
        let _: Vec<std::path::PathBuf> = files;
        eprintln!("Suviy: this system has no window yet; use --terminal");
        std::process::exit(1);
    }
}
