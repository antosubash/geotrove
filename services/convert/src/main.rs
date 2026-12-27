//! Turns uploaded files into map-ready ones, each job in a sandbox of its own.

mod sandbox;

use std::process::ExitCode;

fn main() -> ExitCode {
    let version = match sandbox::gdal_version() {
        Ok(version) => version,
        Err(error) => {
            eprintln!("The sandbox does not start: {error}");
            return ExitCode::FAILURE;
        }
    };

    if std::env::args().nth(1).as_deref() == Some("check") {
        println!("{version}");
        return ExitCode::SUCCESS;
    }

    println!("Ready with {version}. Waiting for jobs.");
    loop {
        std::thread::park();
    }
}
