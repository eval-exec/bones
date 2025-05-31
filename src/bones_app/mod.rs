mod app;
mod dfs;
mod icon;
mod log;
mod bones_task;

use std::path::{Path, PathBuf};

use ::log::info;
use app::BonesApp;
use clap::{command, Parser as ClapParser};
use log::init_log;
use tree_sitter::Language;

use clap::ColorChoice;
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

    /// --null, -0
    #[clap(long)]
    null: bool,

    /// --column, show column number
    #[clap(long)]
    column: bool,

    /// --align, show whitespace to align the result after filename
    #[clap(long, default_value = "0")]
    align: u8,

    #[clap(long, default_value = "auto")]
    color: ColorChoice,
}

pub fn run() {
    let cli = Cli::parse();
    // You can check the value provided by positional arguments, or option arguments

    //     colored::control::set_override(true);
    match cli.color {
        ColorChoice::Always => colored::control::set_override(true),
        ColorChoice::Never => colored::control::set_override(false),
        ColorChoice::Auto => colored::control::set_override(true),
    }

    if let Some(log_file) = cli.log_file.clone() {
        if let Err(err) = init_log(log_file) {
            eprintln!("Failed to initialize log: {err}");
        }
    };

    info!("-------------------------------------log inited---------------------------------------------");
    let bones_app = BonesApp::new(cli);
    bones_app.run();
}

pub(crate) fn get_language(file: &Path) -> Option<Language> {
    let ext = file.extension()?.to_os_string().into_string().ok()?;
    let ext = ext.as_str();
    let language_fn = match ext {
        "rs" => tree_sitter_rust::LANGUAGE,
        "go" => tree_sitter_go::LANGUAGE,
        "c" => tree_sitter_c::LANGUAGE,
        "cpp" | "c++" | "cxx" | "h" | "hpp" | "cc" | "hh" => tree_sitter_cpp::LANGUAGE,
        "csharp" | "cs" => tree_sitter_c_sharp::LANGUAGE,
        "java" => tree_sitter_java::LANGUAGE,
        "js" => tree_sitter_javascript::LANGUAGE,
        "ts" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        "tsx" => tree_sitter_typescript::LANGUAGE_TSX,
        "html" => tree_sitter_html::LANGUAGE,
        "css" => tree_sitter_css::LANGUAGE,
        "php" => tree_sitter_php::LANGUAGE_PHP,
        "py" => tree_sitter_python::LANGUAGE,
        "rb" => tree_sitter_ruby::LANGUAGE,
        "lua" => tree_sitter_lua::LANGUAGE,
        "scala" => tree_sitter_scala::LANGUAGE,
        "swift" => tree_sitter_swift::LANGUAGE,
        "zig" => tree_sitter_zig::LANGUAGE,
        "ocaml" | "ml" | "mli" => tree_sitter_ocaml::LANGUAGE_OCAML,
        "bash" | "sh" => tree_sitter_bash::LANGUAGE,
        _ => {
            return None;
        }
    };
    let language = Language::new(language_fn);
    Some(language)
}
