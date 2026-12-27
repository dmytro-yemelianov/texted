//! A writing as a picture of real paper.
use crate::Said;
use suviy_ink::Sheet;
use suviy_live::{Live, Options, Paper, Real};

#[derive(Clone, Copy)]
pub enum File {
    Png,
    Jpeg,
}
/// Takes the options of paper and pen out of those that were said.
pub fn take(said: &mut Said) -> Result<Real, String> {
    let mut own = Said::new();
    for name in [
        "dpi", "stock", "under", "press", "uneven", "pace", "quality", "ink",
    ] {
        if let Some(value) = said.remove(name) {
            own.insert(name.into(), value);
        }
    }
    // The hand that is named first is a face.
    if let Some(side) = said.remove("side") {
        own.insert("hand".into(), side);
    }
    // Graphite is not blue unless someone says so.
    if let Some(colour) = said.get("color") {
        own.insert("color".into(), colour.clone());
    }
    serde_json::from_value(own.into()).map_err(|e| e.to_string())
}
/// Makes letters as high as people write them, in millimetres, unless they are `sized`.
pub fn natural(live: &mut Live, sized: bool) -> Result<(), String> {
    if !sized {
        let mut options: Options = live.options().clone();
        // Notebooks have squares of 5 mm, and a letter fills one.
        let small = if options.paper == Paper::Plain {
            3.
        } else {
            5.
        };
        options.size = small / live.x_height();
        live.set(options)?;
    }
    Ok(())
}
/// The file. Lengths are in millimetres.
pub fn draw(real: &Real, live: &mut Live, sized: bool, file: File) -> Result<Vec<u8>, String> {
    natural(live, sized)?;
    let sheet = live.on_paper(real)?.sheet;
    // Either prints in its true size.
    match file {
        File::Png => png(&sheet, real.dpi),
        File::Jpeg => jpeg(&sheet, real.dpi),
    }
}
/// Photographs of paper are what JPEG was made for: a tenth of a PNG file, and sooner done.
fn jpeg(sheet: &Sheet, dpi: f32) -> Result<Vec<u8>, String> {
    use jpeg_encoder::{ColorType, Encoder, PixelDensity, SamplingFactor};
    let side = |v: usize| {
        u16::try_from(v).map_err(|_| "too large for a .jpg: take a .png or fewer dpi".to_owned())
    };
    let [width, height] = sheet.size();
    let (width, height) = (side(width)?, side(height)?);
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, 90);
    encoder.set_density(PixelDensity::dpi(dpi.round() as u16));
    // Paper has hardly any colour of its own, and lines are too fine at 1200 dpi to lose any.
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    encoder
        .encode(&sheet.picture(), width, height, ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    Ok(file)
}
/// Prints in its true size, for the file says how many points there are to a metre.
fn png(sheet: &Sheet, dpi: f32) -> Result<Vec<u8>, String> {
    let [width, height] = sheet.size().map(|v| v as u32);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // Packing harder saves a quarter of the file and takes four times as long as the rest.
    encoder.set_compression(png::Compression::Fast);
    let metre = (dpi / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: metre,
        yppu: metre,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&sheet.picture())
        .and_then(|()| writer.finish())
        .map_err(|e| e.to_string())?;
    Ok(file)
}
