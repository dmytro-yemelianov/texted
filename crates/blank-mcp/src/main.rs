//! Gives agents the commands of Blank as tools.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    rukopys_door::run(rukopys_door::Door {
        app: blank::APP,
        version: env!("CARGO_PKG_VERSION"),
        guide: "Blank makes paper forms with zones to write in. Begin with form_template or form_add, see the sheet with pages_look, and take it out with export_pdf: its zones are PDF form fields. To fill in a PDF form by hand, its own or anyone's, call fill_read and then fill_write.",
        own: || blank::open(&blank::hands_folder()),
    })
}
