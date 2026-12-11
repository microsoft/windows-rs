//! Live WebView2 self-test that reports TAP results.

#![windows_subsystem = "console"]

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

mod fixtures;
mod harness;
mod registry;

use harness::Harness;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|arg| arg == "--list-fixtures") {
        for (name, _) in registry::FIXTURES {
            println!("{name}");
        }
        return ExitCode::SUCCESS;
    }

    let filter = args
        .iter()
        .position(|arg| arg == "--filter")
        .and_then(|index| args.get(index + 1).cloned());
    let headless = args.iter().any(|arg| arg == "--headless");
    let interactive = !headless && std::io::stdout().is_terminal();

    let harness = match Harness::bootstrap("windows-webview - self-test") {
        Ok(harness) => harness,
        Err(error) => {
            println!("TAP version 14");
            println!("Bail out! WebView2 bootstrap failed: {error:?}");
            let _ = std::io::stdout().flush();
            return ExitCode::FAILURE;
        }
    };

    let fixtures: Vec<&(&str, registry::FixtureFn)> = registry::FIXTURES
        .iter()
        .filter(|(name, _)| match &filter {
            Some(filter) => name
                .to_ascii_lowercase()
                .contains(&filter.to_ascii_lowercase()),
            None => true,
        })
        .collect();

    println!("TAP version 14");
    println!("1..{}", fixtures.len());
    let _ = std::io::stdout().flush();

    for (index, entry) in fixtures.iter().enumerate() {
        let (name, fixture) = **entry;
        let number = index + 1;
        let before = harness.failures();

        harness.reset();
        fixture(&harness);

        if harness.failures() == before {
            println!("ok {number} - {name}");
        } else {
            println!("not ok {number} - {name}");
        }
        let _ = std::io::stdout().flush();
    }

    let failures = harness.failures();
    println!("# {failures} failure(s) across {} fixtures", fixtures.len());
    let _ = std::io::stdout().flush();

    if interactive {
        eprintln!("self-test: fixtures complete. Close the window to exit.");
        windows_window::run();
    }

    drop(harness);
    #[cfg(windows_cast_diagnostics)]
    assert_eq!(windows_core::imp::live_objects(), Default::default());

    if failures > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
