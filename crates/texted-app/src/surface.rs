//! Presentation adapters; the application controller never owns a second terminal UI.
use crate::{cursor_ui::Shape, gpu, graphics::DrawList};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use texted_app::{
    cell_grid::{AnsiWriter, CellGrid},
    framebuffer::ScreenMapping,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PhysicalSize {
    pub width: u32,
    pub height: u32,
}
impl PhysicalSize {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}
/// The system window the editor draws in, whichever system it is.
pub(crate) trait SystemWindow: Send + Sync {
    fn inner_size(&self) -> PhysicalSize;
    fn request_redraw(&self);
    fn set_title(&self, title: &str);
    fn set_visible(&self, value: bool);
    fn set_minimized(&self, value: bool);
    fn focus_window(&self);
    fn set_cursor_visible(&self, value: bool);
    fn set_cursor_shape(&self, value: Shape);
}
pub(crate) enum Host {
    Native(Arc<dyn SystemWindow>),
    Cells {
        size: Mutex<PhysicalSize>,
        graphics: bool,
        redraw: Arc<AtomicBool>,
        title: Mutex<String>,
    },
}
impl Host {
    pub fn native(window: Arc<dyn SystemWindow>) -> Arc<Self> {
        Arc::new(Self::Native(window))
    }
    pub fn cells(columns: u16, rows: u16, redraw: Arc<AtomicBool>) -> Arc<Self> {
        Arc::new(Self::Cells {
            graphics: false,
            size: Mutex::new(PhysicalSize::new(
                u32::from(columns) * 8,
                u32::from(rows) * 16,
            )),
            redraw,
            title: Mutex::new(String::new()),
        })
    }
    pub fn is_cells(&self) -> bool {
        matches!(
            self,
            Self::Cells {
                graphics: false,
                ..
            }
        )
    }
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Cells { .. })
    }
    pub fn graphics(
        size: crate::kitty::Size,
        redraw: Arc<AtomicBool>,
    ) -> Result<Arc<Self>, String> {
        let (w, h) = size.pixels()?;
        Ok(Arc::new(Self::Cells {
            size: Mutex::new(PhysicalSize::new(w, h)),
            graphics: true,
            redraw,
            title: Mutex::new(String::new()),
        }))
    }
    pub fn resize_graphics(&self, size: crate::kitty::Size) -> Result<(), String> {
        let (w, h) = size.pixels()?;
        if let Self::Cells { size, redraw, .. } = self {
            *size.lock().unwrap() = PhysicalSize::new(w, h);
            redraw.store(true, Ordering::Release);
        }
        Ok(())
    }
    pub fn inner_size(&self) -> PhysicalSize {
        match self {
            Self::Native(w) => w.inner_size(),
            Self::Cells { size, .. } => *size.lock().unwrap(),
        }
    }
    pub fn resize_cells(&self, columns: u16, rows: u16) {
        if let Self::Cells { size, redraw, .. } = self {
            *size.lock().unwrap() =
                PhysicalSize::new(u32::from(columns.max(1)) * 8, u32::from(rows.max(1)) * 16);
            redraw.store(true, Ordering::Release);
        }
    }
    pub fn request_redraw(&self) {
        match self {
            Self::Native(w) => w.request_redraw(),
            Self::Cells { redraw, .. } => redraw.store(true, Ordering::Release),
        }
    }
    pub fn take_redraw(&self) -> bool {
        match self {
            Self::Cells { redraw, .. } => redraw.swap(false, Ordering::AcqRel),
            _ => false,
        }
    }
    pub fn set_title(&self, title: &str) {
        match self {
            Self::Native(w) => w.set_title(title),
            Self::Cells { title: current, .. } => {
                let mut current = current.lock().unwrap();
                if *current != title {
                    *current = title.into();
                }
            }
        }
    }
    pub fn title(&self) -> String {
        match self {
            Self::Cells { title, .. } => title.lock().unwrap().clone(),
            Self::Native(_) => String::new(),
        }
    }
    pub fn set_visible(&self, value: bool) {
        if let Self::Native(w) = self {
            w.set_visible(value);
        }
    }
    pub fn set_minimized(&self, value: bool) {
        if let Self::Native(w) = self {
            w.set_minimized(value);
        }
    }
    pub fn focus_window(&self) {
        if let Self::Native(w) = self {
            w.focus_window();
        }
    }
    pub fn set_cursor_visible(&self, value: bool) {
        if let Self::Native(w) = self {
            w.set_cursor_visible(value);
        }
    }
    pub fn set_cursor_shape(&self, value: Shape) {
        if let Self::Native(w) = self {
            w.set_cursor_shape(value);
        }
    }
}
pub(crate) enum Renderer {
    Native(Box<gpu::Renderer>),
    Kitty {
        raster: crate::raster::Rasterizer,
        writer: crate::kitty::Writer,
        size: crate::kitty::Size,
        output: Box<dyn std::io::Write + Send>,
    },
    Cells {
        ansi: AnsiWriter,
        output: Option<Box<dyn std::io::Write + Send>>,
        frame: Option<CellGrid>,
    },
}
impl Renderer {
    pub fn kitty(
        size: crate::kitty::Size,
        output: Box<dyn std::io::Write + Send>,
        registry: crate::kitty::Registry,
    ) -> Self {
        Self::Kitty {
            size,
            output,
            raster: crate::raster::Rasterizer::default(),
            writer: crate::kitty::Writer::new(registry),
        }
    }
    pub fn resize_graphics(&mut self, size: crate::kitty::Size) {
        if let Self::Kitty {
            size: current,
            writer,
            ..
        } = self
        {
            *current = size;
            writer.invalidate();
        }
    }
    pub fn suspend(&mut self) -> Result<(), String> {
        match self {
            Self::Kitty { writer, output, .. } => writer.suspend(output).map_err(|e| e.to_string()),
            _ => {
                self.invalidate();
                Ok(())
            }
        }
    }
    pub fn cells(output: Option<Box<dyn std::io::Write + Send>>) -> Self {
        Self::Cells {
            ansi: AnsiWriter::default(),
            output,
            frame: None,
        }
    }
    pub fn invalidate(&mut self) {
        match self {
            Self::Cells { ansi, .. } => ansi.invalidate(),
            Self::Kitty { writer, .. } => writer.invalidate(),
            _ => {}
        }
    }
    pub fn description(&self) -> &str {
        match self {
            Self::Native(gpu) => &gpu.description,
            Self::Cells { .. } => "ANSI cell grid",
            Self::Kitty { .. } => "Kitty bitmap framebuffer",
        }
    }
    pub fn frame(&self) -> Option<&CellGrid> {
        match self {
            Self::Cells { frame, .. } => frame.as_ref(),
            _ => None,
        }
    }
    pub fn render(
        &mut self,
        draws: &DrawList,
        width: u32,
        height: u32,
        mapping: ScreenMapping,
    ) -> Result<bool, String> {
        match self {
            Self::Native(gpu) => gpu.render(draws, width, height, mapping),
            Self::Kitty {
                raster,
                writer,
                size,
                output,
            } => {
                let pixels = raster.render(draws, width, height, mapping)?;
                writer
                    .write_frame(output, *size, pixels)
                    .map_err(|e| e.to_string())?;
                Ok(true)
            }
            Self::Cells {
                ansi,
                output,
                frame,
            } => {
                let grid = draws
                    .cell_grid(
                        (width / 8).max(1) as usize,
                        (height / 16).max(1) as usize,
                        [8., 16.],
                    )
                    .map_err(str::to_owned)?;
                if let Some(output) = output {
                    ansi.write_frame(output, &grid).map_err(|e| e.to_string())?;
                }
                *frame = Some(grid);
                Ok(true)
            }
        }
    }
}
