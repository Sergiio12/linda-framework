//! The `#[linda_application]` main-path, compiled as the binary it targets.
//!
//! The attribute is the only thing the generated mains put on their `main`:
//! applied to an async `main` it injects `#[::linda::tokio::main(crate =
//! "linda::tokio")]`, which in this harness resolves to the poll-once double.
//! This body has no pending awaits, so it runs to completion behind the
//! doubled attribute: everything the template's `main` does before the
//! registry-bound part — the environment load, the logging wiring, a
//! `log_info!` through the real macro — executes, and the runner prints the
//! harness summary line, the same convention as the scheduler runner.

use linda::core::Environment;
use linda::linda_application;

#[linda_application]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let environment = Environment::from_directory_with_variables(
        ".",
        Vec::<String>::new(),
        Vec::<(String, String)>::new(),
    )?;
    linda::core::LogRegistry::global().apply_environment(&environment)?;
    linda::log_info!(
        target: "app",
        "macro contract application on {}",
        environment.get_or("application.name", "unnamed")
    );
    println!(
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
    );
    Ok(())
}
