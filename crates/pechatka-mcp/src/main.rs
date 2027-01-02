//! Gives agents the commands of Pechatka as tools.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    rukopys_door::run(rukopys_door::Door {
        app: pechatka::APP,
        version: env!("CARGO_PKG_VERSION"),
        guide: "Pechatka designs rubber stamps and shows how they print on paper. Begin with design_template or design_add and see the drawing with look_design. Choose rubber, ink, hand and paper with print_preset or print_set and see the print with look_print, close up with its zoom. look_rubber shows the stamp as a body from any side, and with pressed what each place carries. Parts of the kinds date and number change by themselves: a run of export_picture counts on, and design_advance keeps the count. export_picture saves prints, each a little different if there are several; export_svg saves the drawing, mirrored for an engraver. Make stamps of the person's own or made-up ones, not copies of seals of authorities or of others.",
        own: pechatka::open,
    })
}
