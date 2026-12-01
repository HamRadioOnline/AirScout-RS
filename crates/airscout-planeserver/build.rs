#[path = "../../packaging/release/version.rs"]
#[allow(dead_code)]
mod version;
#[path = "../../packaging/windows/embed-icon.rs"]
mod windows;

use std::path::Path;

fn main() {
    version::emit(Path::new("../../Cargo.toml"));
    windows::embed_icon(
        Path::new("../../packaging/icons/AirScout-RS-PlaneServer.ico"),
        "airscout-planeserver",
    );
}
