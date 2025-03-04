mod app;
mod log;

use std::path::PathBuf;

use ::log::info;
use app::BonesApp;
use clap::{command, Parser as ClapParser};
use log::init_log;

#[derive(ClapParser, Clone)]
#[command(version, about, long_about = None)]
struct Cli {
    /// Optional name to operate on
    #[clap(default_values = ["."]) ]
    scoop: Vec<PathBuf>,

    /// print logs to file
    #[clap(short, long)]
    log_file: Option<PathBuf>,

    /// --heading Print matches grouped by each file.
    #[clap(long)]
    heading: bool,
}

pub fn run() {
    let cli = Cli::parse();
    // You can check the value provided by positional arguments, or option arguments

    if let Some(log_file) = cli.log_file.clone() {
        if let Err(err) = init_log(log_file) {
            eprintln!("Failed to initialize log: {}", err);
        }
    };

    info!("log inited");
    let bones_app = BonesApp::new(cli);
    bones_app.run();
}
