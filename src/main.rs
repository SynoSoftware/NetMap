#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("NetMap requires a Windows MSVC target");

mod app;
mod connections;
mod geography;
mod geolocation;
mod host;
mod http;
mod map;
mod units;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("NetMap startup failed: {error}");
        if !app::unattended(std::env::args_os().skip(1)) {
            host::show_startup_error(&error);
        }
        std::process::exit(1);
    }
}
