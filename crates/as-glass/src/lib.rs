//! Shared Liquid Glass styling, GPU backdrop and background editor for all
//! AirScout-RS desktop windows.
#![forbid(unsafe_code)]

pub mod backdrop;
pub mod live;
pub mod popup;
pub mod style;

/// Session-only appearance override from `--glass` or `--classic` CLI flags.
pub fn appearance_override(args: &[String]) -> Option<bool> {
    let mut choice = None;
    for arg in args {
        match arg.as_str() {
            "--glass" => choice = Some(true),
            "--classic" => choice = Some(false),
            _ => {}
        }
    }
    choice
}

/// Resolve the starting appearance from the saved preference and optional CLI override.
pub fn initial_glass(saved_enabled: bool, cli_override: Option<bool>) -> bool {
    cli_override.unwrap_or(saved_enabled)
}
