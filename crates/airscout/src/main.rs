//! AirScout-RS GUI entry point.
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

use airscout::app::{data_dir, AirScoutApp, RootApp};
use airscout::cleanup::clean_flag;
use as_settings::Settings;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().skip(1).any(|a| a == "--version") {
        println!("airscout {}", env!("AIRSCOUT_VERSION"));
        return Ok(());
    }
    if args.iter().skip(1).any(|a| a == "--help" || a == "-h") {
        println!(concat!(
            "Usage: airscout [OPTIONS]\n\n",
            "  --clean    Open the data cleanup dialog\n",
            "  --glass    Start with the Liquid Glass layout for this session\n",
            "  --classic  Start with the classic layout for this session\n",
            "  --help     Print help\n",
            "  --version  Print version"
        ));
        return Ok(());
    }
    let appearance = as_glass::appearance_override(&args[1..]);

    // walkers is built without default features (aws-lc-rs breaks the Windows cross build),
    // so pick the ring provider here. Err means one is already installed: fine.
    // rustls 0.23.48 deprecates the ring provider (no post-quantum key exchange).
    // Kept until a provider switch is decided; the other call sites carry the same allow.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut viewport = egui::ViewportBuilder::default().with_icon(egui::IconData {
        rgba: include_bytes!("../assets/app-icon.rgba").to_vec(),
        width: 32,
        height: 32,
    });
    let root = if clean_flag(&args) {
        // The dialog runs before any database is opened.
        // The 624×370 client of `CleanupDlg` (D-057) with its caption row and frame.
        viewport = viewport.with_inner_size([680.0, 460.0]);
        RootApp::with_cleanup(Settings::default_path(), data_dir())
    } else {
        let app = AirScoutApp::new(Settings::default_path(), &data_dir());
        let (size, pos) = app.window_geometry();
        // The default client is 1008×730, plus the Rust-only menu bar (D-002).
        let size = size.unwrap_or([1008.0, 730.0 + airscout::ui::MENU_HEIGHT]);
        viewport = viewport.with_inner_size(size);
        if let Some(p) = pos {
            viewport = viewport.with_position(p);
        }
        RootApp::new(app)
    };
    eframe::run_native(
        "AirScout-RS",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            let glass = airscout::ui::glass::GlassDesktop::new(cc, appearance);
            Ok(Box::new(root.with_glass(glass)))
        }),
    )
}
