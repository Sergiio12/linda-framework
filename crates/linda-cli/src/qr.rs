//! The `--qr` family of flags: a scannable code for the dev server URL.
//!
//! The encoder, the renderings and the address rewriting live in
//! [`linda_core::qr`], so the CLI, `/actuator/qr` and the dashboard draw the
//! same symbol; this module keeps what is specific to a terminal: the request
//! the flags fill in and the printing.

use linda_core::qr::{
    default_inverted_for_terminal, local_ipv4, reachable_url, terminal_panel, QrOptions, QrRequest,
};

/// Prints [`terminal_panel`] for `url` on standard output.
///
/// The address is first rewritten to one this machine is reachable at, and the
/// polarity follows the terminal unless the request overrides it, so the common
/// case of `linda run --qr` on a laptop with a dark theme needs no flags.
pub fn print_panel(url: &str, request: QrRequest) {
    let reachable = reachable_url(url, local_ipv4());
    if reachable != url {
        println!("Using this machine's network address: {reachable}");
    }
    let inverted = request
        .inverted
        .unwrap_or_else(default_inverted_for_terminal);
    let options = QrOptions {
        error_correction: request.error_correction,
        ..QrOptions::default()
    };
    match terminal_panel(&reachable, options, inverted, request.ascii) {
        Ok(panel) => print!("{panel}"),
        Err(error) => {
            eprintln!("cargo-linda: cannot draw a QR code for {reachable}: {error}");
        }
    }
    let _ = std::io::Write::flush(&mut std::io::stdout());
}
