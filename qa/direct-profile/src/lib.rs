// Compile the actual editor modules, not separate test implementations.
#[path = "../../../src/opencloud_auth.rs"]
mod opencloud_auth;
#[path = "../../../src/opencloud_ui.rs"]
mod opencloud_ui;

fn choose_snapshot_folder() -> Option<std::path::PathBuf> {
    None
}
