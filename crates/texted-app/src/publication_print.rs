//! macOS print panel for the exact exported A4 PDF. Never bypasses the panel.
#[cfg(target_os = "macos")]
pub fn show(path: &std::path::Path) -> Result<bool, String> {
    use objc2::{
        class, msg_send,
        rc::Retained,
        runtime::{AnyObject, Bool},
    };
    use objc2_foundation::{NSSize, NSString, NSURL};
    #[link(name = "PDFKit", kind = "framework")]
    extern "C" {}
    unsafe {
        let main: Bool = msg_send![class!(NSThread), isMainThread];
        if !main.as_bool() {
            return Err("The print panel requires the main thread".into());
        }
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let running: Bool = msg_send![app, isRunning];
        if !running.as_bool() {
            let _: Bool = msg_send![app,setActivationPolicy:1isize];
            let _: () = msg_send![app, finishLaunching];
        }
        let _: () = msg_send![app,activateIgnoringOtherApps:Bool::YES];
        let text = path.to_str().ok_or("The print path is not valid UTF-8")?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        let allocated: *mut AnyObject = msg_send![class!(PDFDocument), alloc];
        let document: *mut AnyObject = msg_send![allocated,initWithURL:&*url];
        let document =
            Retained::from_raw(document).ok_or("Could not open the generated PDF for printing")?;
        let shared: Retained<AnyObject> = msg_send![class!(NSPrintInfo), sharedPrintInfo];
        let info: Retained<AnyObject> = msg_send![&*shared, copy];
        let _: () = msg_send![&*info,setPaperSize:NSSize{width:f64::from(texted_layout::page::A4[0]),height:f64::from(texted_layout::page::A4[1])}];
        let _: () = msg_send![&*info,setScalingFactor:1.0f64];
        let _: () = msg_send![&*info,setLeftMargin:0.0f64];
        let _: () = msg_send![&*info,setRightMargin:0.0f64];
        let _: () = msg_send![&*info,setTopMargin:0.0f64];
        let _: () = msg_send![&*info,setBottomMargin:0.0f64];
        let _: () = msg_send![&*info,setOrientation:0usize];
        let operation: Option<Retained<AnyObject>> = msg_send![&*document,printOperationForPrintInfo:&*info,scalingMode:0usize,autoRotate:Bool::NO];
        let operation = operation.ok_or("Could not create the print operation")?;
        let _: () = msg_send![&*operation,setShowsPrintPanel:Bool::YES];
        let _: () = msg_send![&*operation,setShowsProgressPanel:Bool::YES];
        let completed: Bool = msg_send![&*operation, runOperation];
        Ok(completed.as_bool())
    }
}
#[cfg(not(target_os = "macos"))]
pub fn show(_path: &std::path::Path) -> Result<bool, String> {
    Err("Use Export PDF and your system's PDF viewer to print".into())
}

/// Owned temporary print input; its lifetime spans the native print operation.
pub(crate) struct Prepared {
    pub path: std::path::PathBuf,
    pub report: crate::publication_pdf::Report,
    directory: std::path::PathBuf,
}
impl Drop for Prepared {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}
pub(crate) fn prepare(
    snapshot: &texted_buffer::BufferSnapshot,
    settings: crate::publication::Settings,
    cancelled: &dyn Fn() -> bool,
) -> Result<Prepared, String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("suviy-print-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&directory).map_err(|e| e.to_string())?;
    let mut output = Prepared {
        path: directory.join("publication.pdf"),
        directory,
        report: crate::publication_pdf::Report {
            pages: 0,
            bytes: 0,
            unsupported_clusters: 0,
        },
    };
    output.report =
        crate::publication_pdf::export_snapshot(&output.path, snapshot, settings, cancelled)?;
    Ok(output)
}
#[derive(serde::Serialize)]
pub struct Request {
    pub process_id: u32,
    pub report: crate::publication_pdf::Report,
}
/// Request a native print panel in a main-thread helper process. The caller
/// receives immediately; only the user's print-panel selection submits a job.
pub fn request_print(
    text: &str,
    settings: crate::publication::Settings,
) -> Result<Request, String> {
    if !cfg!(target_os = "macos") {
        return Err("The print panel is available on macOS; export PDF for other systems".into());
    }
    if text.len() > 8 * 1024 * 1024 {
        return Err("Printing is limited to 8 MiB of UTF-8 text".into());
    }
    let snapshot = texted_buffer::TextBuffer::from_string(text.into()).create_snapshot();
    request_print_snapshot(&snapshot, settings)
}
pub fn request_print_snapshot(
    snapshot: &texted_buffer::BufferSnapshot,
    settings: crate::publication::Settings,
) -> Result<Request, String> {
    if !cfg!(target_os = "macos") {
        return Err("The print panel is available on macOS; export PDF for other systems".into());
    }
    if snapshot.total_bytes > 8 * 1024 * 1024 {
        return Err("Printing is limited to 8 MiB of UTF-8 text".into());
    }
    let prepared = prepare(snapshot, settings, &|| false)?;
    launch_prepared(prepared)
}
pub(crate) fn launch_prepared(prepared: Prepared) -> Result<Request, String> {
    let executable = if let Some(path) = std::env::var_os("SUVIY_APP_PATH") {
        std::path::PathBuf::from(path)
    } else {
        let sibling = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("suviy");
        if sibling.is_file() {
            sibling
        } else {
            std::path::PathBuf::from("/Applications/Suviy.app/Contents/MacOS/suviy")
        }
    };
    let child = std::process::Command::new(executable)
        .arg("--print-pdf")
        .arg(&prepared.path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not open Suviy's print panel: {e}"))?;
    let request = Request {
        process_id: child.id(),
        report: prepared.report.clone(),
    };
    // Keep ownership outside the closure too so spawn failure can terminate
    // this exact child and release its generated temporary input.
    let pending = std::sync::Arc::new(std::sync::Mutex::new(Some((child, prepared))));
    let worker = pending.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("publication-print-wait".into())
        .spawn(move || {
            if let Some((mut child, prepared)) = worker.lock().unwrap().take() {
                let _ = child.wait();
                drop(prepared);
            }
        })
    {
        if let Some((mut child, _)) = pending.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        return Err(format!("Could not monitor print panel: {error}"));
    }
    Ok(request)
}

/// Standalone native host used by --print-pdf. The print operation starts only
/// after AppKit's main event loop is running, so its panel/XPC services can attach.
#[cfg(target_os = "macos")]
pub(crate) fn run_helper(path: &std::path::Path) -> Result<bool, String> {
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    let path = path.to_path_buf();
    dispatch2::DispatchQueue::main().exec_async(move || {
        let result = show(&path);
        let code = match result {
            Ok(true) => {
                println!("Print job submitted");
                0
            }
            Ok(false) => {
                println!("Printing cancelled");
                0
            }
            Err(error) => {
                eprintln!("Suviy: {error}");
                1
            }
        };
        std::process::exit(code);
    });
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: Bool = msg_send![app,setActivationPolicy:0isize];
        let _: () = msg_send![app, run];
    }
    Err("The print-panel event loop ended unexpectedly".into())
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn run_helper(path: &std::path::Path) -> Result<bool, String> {
    show(path)
}
