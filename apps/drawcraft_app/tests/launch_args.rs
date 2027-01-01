//! Exercise the actual desktop executable without a graphics session.
use std::process::{Command, Output};

/// Removing the display variables makes unexpected GUI initialization fail,
/// instead of leaving a waiting window open during the test.
fn run_headless(flag: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_drawcraft"))
        .arg(flag)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .expect("run the built desktop executable")
}

#[test]
fn version_flags_print_version_and_exit() {
    for flag in ["--version", "-V"] {
        let output = run_headless(flag);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            concat!("DrawCraft ", env!("CARGO_PKG_VERSION"))
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn help_flags_print_usage_without_opening_window() {
    for flag in ["--help", "-h"] {
        let output = run_headless(flag);
        assert!(output.status.success(), "{output:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: drawcraft [FILE.drawcraft ...]"));
        assert!(help.contains("drawcraft-cli --help"));
        assert!(output.stderr.is_empty());
    }
}
