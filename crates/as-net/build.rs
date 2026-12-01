#[path = "../../packaging/release/version.rs"]
#[allow(dead_code)]
mod version;

use std::path::Path;

fn main() {
    version::emit(Path::new("../../Cargo.toml"));
}
