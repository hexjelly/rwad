mod app;
mod imaging;

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser)]
#[command(name = "wadview", about = "GUI viewer for Doom WAD files")]
struct Args {
    /// Path to a WAD file to open on startup
    file: Option<PathBuf>,
}

fn main() {
    let args = Args::parse();
    app::run(args.file);
}
