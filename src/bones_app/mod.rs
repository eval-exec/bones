mod app;
mod bones_task;
mod icon;
mod log;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{ColorChoice, Parser as ClapParser};
use log::init_log;
use tree_sitter::Language;

#[derive(ClapParser, Clone, Debug)]
#[command(version, about, long_about = None)]
pub struct Cli {
    /// Files or directories to inspect.
    #[clap(default_values = ["."])]
    pub scoop: Vec<PathBuf>,

    /// Print logs to FILE.
    #[clap(short, long)]
    pub log_file: Option<PathBuf>,

    /// Separate the path from the location with NUL instead of ':'.
    #[clap(long)]
    pub null: bool,

    /// Include the column number in output.
    #[clap(long)]
    pub column: bool,

    /// Pad the location column before the definition.
    #[clap(long, default_value = "0")]
    pub align: u8,

    #[clap(long, default_value = "auto")]
    pub color: ColorChoice,

    /// Read `path:line[:column]` records from stdin and print the
    /// enclosing definition for each one.
    #[clap(long)]
    pub query: bool,
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.color {
        ColorChoice::Always => colored::control::set_override(true),
        ColorChoice::Never => colored::control::set_override(false),
        ColorChoice::Auto => {
            colored::control::set_override(std::io::stdout().is_terminal())
        }
    }

    if let Some(log_file) = cli.log_file.clone() {
        if let Err(err) = init_log(log_file) {
            eprintln!("bones: failed to initialize logging: {err:#}");
        }
    }

    if cli.query {
        app::run_query(&cli)
    } else {
        app::run_index(&cli)
    }
}

pub(crate) fn get_language(file: &Path) -> Option<Language> {
    let ext = file.extension()?.to_os_string().into_string().ok()?;
    let language_fn = match ext.as_str() {
        "rs" => tree_sitter_rust::LANGUAGE,
        "go" => tree_sitter_go::LANGUAGE,
        "c" => tree_sitter_c::LANGUAGE,
        "cpp" | "c++" | "cxx" | "h" | "hpp" | "cc" | "hh" => {
            tree_sitter_cpp::LANGUAGE
        }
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
        _ => return None,
    };
    Some(Language::new(language_fn))
}

pub(crate) fn is_supported_file(file: &Path) -> bool {
    get_language(file).is_some()
}
