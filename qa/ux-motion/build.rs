use std::{env, fs, path::Path};
fn main() {
    // Compile the actual production tab-strip methods against the real egui
    // API. Only Editor state/theme plumbing is provided by the fixture.
    let path = Path::new("../../src/studio_ribbon.rs");
    println!("cargo:rerun-if-changed={}", path.display());
    let source = fs::read_to_string(path).unwrap();
    let bg_start = source.find("fn paint_tab_motion_background(").unwrap();
    let bg_end = source[bg_start..].find("\nimpl Editor {").unwrap() + bg_start;
    let method_start = source.find("    fn paint_ribbon_tab_strip(").unwrap();
    let method_end = source[method_start..]
        .find("\n    fn paint_ribbon_tabs_studio(")
        .unwrap()
        + method_start;
    let output = format!(
        "{}\nimpl Editor {{\n{}\n}}\n",
        &source[bg_start..bg_end],
        &source[method_start..method_end]
    );
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("actual_ribbon_strip.rs"),
        output,
    )
    .unwrap();
}
