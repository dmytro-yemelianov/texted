//! Gives agents the commands of Rukopys as tools.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    rukopys_door::run(rukopys_door::Door {
        app: rukopys::APP,
        version: env!("CARGO_PKG_VERSION"),
        guide: "Rukopys writes a text by hand on sheets of paper. Set the text with text_set, how it is written with look_preset and look_set, see it with pages_look, and take it out with export_pdf.",
        own: || rukopys::open(&rukopys::hands_folder()),
    })
}
