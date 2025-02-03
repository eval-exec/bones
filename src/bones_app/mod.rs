mod app;

use std::path::{Path, PathBuf};

use app::BonesApp;
use clap::{command, Parser as ClapParser};
#[derive(ClapParser)]
#[command(version, about, long_about = None)]
struct Cli {
    /// Optional name to operate on
    scoop: Option<Vec<String>>,
}

pub fn run() {
    let cli = Cli::parse();
    // You can check the value provided by positional arguments, or option arguments

    let scoop = {
        match cli.scoop.as_deref() {
            Some(name) => name.iter().map(PathBuf::from).collect(),
            _ => [Path::new(".").to_path_buf()].into(),
        }
    };
    let bones_app = BonesApp::new(scoop);
    bones_app.run();
}
