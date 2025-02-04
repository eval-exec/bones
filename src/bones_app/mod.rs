mod app;

use std::path::{ PathBuf};

use app::BonesApp;
use clap::{command, Parser as ClapParser};

#[derive(ClapParser, Clone)]
#[command(version, about, long_about = None)]
struct Cli {
    /// Optional name to operate on
    #[clap(default_values = ["."]) ]
    scoop: Vec<PathBuf>,

    /// --heading Print matches grouped by each file.
    #[clap(long)]
    heading: bool,
}

pub fn run() {
    let cli = Cli::parse();
    // You can check the value provided by positional arguments, or option arguments

    let bones_app = BonesApp::new(cli);
    bones_app.run();
}
