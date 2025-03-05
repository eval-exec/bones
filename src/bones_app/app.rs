use colored::Colorize;
use crossbeam_channel::select;
use crossbeam_channel::{Receiver, Sender};
use log::{debug, error, info};
use std::path::Path;
use std::{
    fmt::Display,
    io::{BufWriter, Stdout, Write},
    path::PathBuf,
    thread::JoinHandle,
};
use tree_sitter::{Language, Parser, Point};

use super::Cli;

#[derive(Clone)]
pub struct BonesApp {
    cli: Cli,
    sender: Sender<BonesTask>,
    receiver: Receiver<BonesTask>,
}

impl BonesApp {
    pub fn new(cli: Cli) -> Self {
        let (sender, receiver) = crossbeam_channel::bounded::<BonesTask>(0);
        Self {
            cli,
            sender,
            receiver,
        }
    }

    fn start_bones_tasks_process(&self, stop_rx: Receiver<()>) -> Vec<JoinHandle<()>> {
        let num_cpus = num_cpus::get();
        let handles: Vec<JoinHandle<()>> = (0..num_cpus)
            .map(|_| {
                let receiver = self.receiver.clone();
                let stop_rx = stop_rx.clone();
                std::thread::spawn(move || loop {
                    select!(
                        recv(receiver) -> task => {
                            if let Ok(task) = task {
                                task.run();
                            }else{
                                error!("must get task");
                            }
                        },
                        recv(stop_rx) -> _ => {
                            return;
                        }
                    );
                })
            })
            .collect();
        handles
    }

    fn collect_bones_tasks(self, stop_tx: Sender<()>) -> JoinHandle<()> {
        std::thread::spawn({
            let stop_tx = stop_tx.clone();
            move || {
                self.cli.scoop.iter().for_each(|scoop| {
                    if scoop.is_dir() {
                        // read all files recursive under dir
                        let files = std::fs::read_dir(scoop).expect("must read dir");
                        files.for_each(|file| {
                            let file = file.expect("must read file");
                            if file.path().is_dir() {
                                self.bones_search_dir(file.path().to_owned())
                                    .expect("must search bones");
                            } else {
                                self.bones_search(file.path().to_owned())
                                    .expect("must search bones");
                            }
                        });
                    } else {
                        self.bones_search(scoop.to_owned())
                            .expect("must search bones");
                    }
                });
                let _ = stop_tx.send(());
            }
        })
    }

    pub fn run(&self) {
        let (stop_tx, stop_rx) = crossbeam_channel::bounded::<()>(0);
        let handle = self.clone().collect_bones_tasks(stop_tx);
        let mut handles = self.start_bones_tasks_process(stop_rx);
        handles.push(handle);
        handles.into_iter().for_each(|handle| {
            handle.join().expect("must join handle");
        });
    }

    fn bones_search_dir(&self, dir: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
        // check is hiddend dir
        {
            let cwd = std::env::current_dir().expect("must get current dir");
            let abs_scoop = {
                if dir.is_absolute() {
                    dir.to_owned()
                } else {
                    cwd.join(&dir)
                }
            };
            if abs_scoop.file_name().is_some_and(|name| name.eq("target")) {
                return Ok(());
            }
            if match abs_scoop.file_name() {
                Some(name) => name.to_str().unwrap().starts_with("."),
                None => false,
            } {
                return Ok(());
            }
        }

        let files = std::fs::read_dir(dir).expect("must read dir");
        files.for_each(|file| {
            let file = file.expect("must read file");
            if file.path().is_dir() {
                self.bones_search_dir(file.path().to_owned())
                    .expect("must search bones");
            } else {
                self.bones_search(file.path().to_owned())
                    .expect("must search bones");
            }
        });
        Ok(())
    }

    fn bones_search(&self, source_file: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
        // check source_file is plain text

        let bones_task = BonesTask { source_file };
        self.sender.send(bones_task).expect("must send bones_task");
        Ok(())
    }
}

struct BonesTask {
    source_file: PathBuf,
}

impl BonesTask {
    fn run(&self) {
        let code_text = {
            match std::fs::read_to_string(self.source_file.clone()) {
                Ok(content) => content,
                Err(_err) => {
                    return;
                }
            }
        };
        debug!("processing source_file: {}", self.source_file.display());

        let mut bones = Bones {
            source_file: self.source_file.clone(),
            code_text,
            bones: Vec::new(),
            lines: BonesLines::new(),
        };
        bones.run();
        debug!("processed source_file: {}", self.source_file.display());
    }
}

struct Bones {
    source_file: PathBuf,
    code_text: String,
    bones: Vec<Bone>,
    lines: BonesLines,
}

impl Bones {
    fn print(&mut self) {
        let max_row_col_width = self
            .lines
            .lines
            .iter()
            .map(|line| {
                (line.location.row + 1).to_string().len() + line.location.column.to_string().len()
            })
            .max()
            .unwrap_or(0);

        for line in &self.lines.lines {
            let line_row_len =
                (line.location.row + 1).to_string().len() + line.location.column.to_string().len();
            let source_file_len = self.source_file.display().to_string().len();
            let white_len = {
                if source_file_len + line_row_len > 50 {
                    0
                } else {
                    50 - (source_file_len + line_row_len)
                }
            };
            self.lines
                .buf
                .write_all(
                    format!(
                        "{}:{}",
                        self.source_file.display().to_string().cyan(),
                        format!(
                            "{}:{}:{}",
                            (line.location.row + 1)
                                .to_string()
                                .custom_color((120, 120, 120)),
                            line.location.column.to_string().custom_color((90, 90, 90)),
                            " ".repeat(white_len)
                        )
                    )
                    .as_bytes(),
                )
                .expect("must write line");
            self.lines
                .buf
                .write_all(line.line.as_bytes())
                .expect("must write line");
            self.lines.buf.write("\n".as_bytes()).unwrap();
        }
    }
}

struct BoneLine {
    location: Point,
    line: String,
}

struct BonesLines {
    buf: BufWriter<Stdout>,
    lines: Vec<BoneLine>,
}

impl BonesLines {
    fn new() -> Self {
        Self {
            buf: BufWriter::new(std::io::stdout()),
            lines: Vec::new(),
        }
    }
}

impl Bones {
    fn run(&mut self) {
        let mut parser = Parser::new();
        if let Some(language) = get_language(self.source_file.as_path()) {
            parser.set_language(&language).unwrap();
            let tree = parser.parse(self.code_text(), None).expect("must get tree");
            let root = tree.root_node();
            // info!("root node: {}", root);
            let mut root_cursor = root.walk();
            self.cursor_traversal(&mut root_cursor, root);
            self.print();
        } else {
            info!("language: {} not known", self.source_file.display());
        }
    }
    fn code_text(&self) -> &[u8] {
        self.code_text.as_bytes()
    }

    fn trim(&mut self, node: tree_sitter::Node, parent_node: tree_sitter::Node) -> Option<Bone> {
        let node_body = node.child_by_field_name("body");
        if node_body.is_none() {
            if node.kind().eq("const_item")
                || node.kind().eq("static_item")
                || node.kind().eq("function_declarator")
                || node.kind().eq("type_declaration")
                || node.kind().eq("field_declarator")
            {
            } else {
                debug!(
                    "trim: no body, node:{}, parent_node: {:?}",
                    node.utf8_text(self.code_text()).unwrap(),
                    parent_node.kind()
                );
                return None;
            }
        }
        match node_body {
            Some(node_body) => {
                let mut cursor = node_body.walk();
                let children = node.children(&mut cursor);
                children.for_each(|c| {
                    debug!(
                        "child: {}: {}",
                        c.grammar_name(),
                        c.utf8_text(self.code_text()).unwrap()
                    );
                });
                let bone_start = node.start_byte();
                let bone_end = node_body.range().start_byte;

                self.fun_name(node, bone_start, bone_end)
            }
            None => {
                info!(
                    "trim node_body: no body: {}",
                    node.utf8_text(self.code_text()).unwrap()
                );
                self.fun_name(node, node.start_byte(), node.end_byte())
            }
        }
    }

    fn fun_name(
        &mut self,
        node: tree_sitter::Node<'_>,
        bone_start: usize,
        bone_end: usize,
    ) -> Option<Bone> {
        let fn_bone =
            unsafe { std::str::from_utf8_unchecked(&self.code_text()[bone_start..bone_end]) };
        let identifier_node = node.child_by_field_name("name");
        let position = match identifier_node {
            Some(identifier_node) => {
                debug!(
                    "have identifier_nodename: {}, {},{}",
                    identifier_node.utf8_text(self.code_text()).unwrap(),
                    identifier_node.start_position(),
                    identifier_node.end_position()
                );
                identifier_node.start_position()
            }
            None => node.start_position(),
        };
        debug!("fn_bone: {}", fn_bone);
        let bone = Bone {
            name: fn_bone.to_string(),
            grammar_name: node.grammar_name().to_string(),
            position,
        };
        Some(bone)
    }

    fn cursor_traversal(
        &mut self,
        cursor: &mut tree_sitter::TreeCursor,
        parent_node: tree_sitter::Node,
    ) {
        if cursor.depth() > 1024 {
            error!(
                "file: {} depth is too deep, maybe infinite loop",
                self.source_file.display()
            );
            return;
        }
        loop {
            let node = cursor.node();
            let pushed = self.analyze_node(node, parent_node);

            let mut cursor_child = cursor.clone();
            if cursor_child.goto_first_child() {
                self.cursor_traversal(&mut cursor_child, node);
            }
            if pushed {
                self.bones.pop();
            }
            if !cursor.goto_next_sibling() {
                return;
            }
        }
    }
    // (eldoc-minibuffer-message "hello world")

    fn analyze_node(&mut self, node: tree_sitter::Node, parent_node: tree_sitter::Node) -> bool {
        if node.is_named() {
            let need = node.grammar_name().ends_with("_item")
                || node.grammar_name().ends_with("declaration")
                || node.grammar_name().ends_with("_declarator")
                || node.grammar_name().ends_with("class_specifier")
                || node.grammar_name().ends_with("_definition");
            if !need {
                return false;
            }
            let mut pushed = false;
            if need {
                if let Some(bone) = self.trim(node, parent_node) {
                    self.bones.push(bone);
                    pushed = true;
                }
            }
            if [
                //cxx
                "function_definition",
                "function_declarator",
                "field_declarator",
                // "field_declaration",
                "class_specifier",
                // "declaration",
                // go
                "type_declaration",
                "method_declaration",
                // rust
                "function_item",
                // "impl_item",
                "const_item",
                "static_item",
                "struct_item",
                "trait_item",
            ]
            .contains(&node.grammar_name())
            {
                self.bones_line().map(|line| self.lines.lines.push(line));
            } else {
                info!(
                    "gramar_name ignore:{}: {}",
                    node.grammar_name(),
                    node.utf8_text(self.code_text()).unwrap()
                );
            }
            if pushed {
                true
            } else {
                false
            }
        } else {
            false
        }
    }
}

/*

tree-sitter-bash = "0.23.3"
tree-sitter-c = "0.23.4"
tree-sitter-c-sharp = "0.23.1"
tree-sitter-commonlisp = "0.3.3"
tree-sitter-cpp = "0.23.4"
tree-sitter-css = "0.23.2"
tree-sitter-dart = "0.0.4"
tree-sitter-elixir = "0.3.3"
tree-sitter-go = "0.23.4"
tree-sitter-html = "0.23.2"
tree-sitter-java = "0.23.5"
tree-sitter-javascript = "0.23.1"
tree-sitter-lua = "0.2.0"
tree-sitter-markdown = "0.7.1"
tree-sitter-ocaml = "0.24.0"
tree-sitter-php = "0.23.11"
tree-sitter-python = "0.23.6"
tree-sitter-ruby = "0.23.1"
tree-sitter-rust = "0.23.0"
tree-sitter-scala = "0.23.4"
tree-sitter-swift = "0.7.0"
tree-sitter-tags = "0.24.2"
tree-sitter-typescript = "0.23.2"
tree-sitter-yuck = "0.0.2"
tree-sitter-zig = "1.1.2"
*/
fn get_language(file: &Path) -> Option<Language> {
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

impl Bones {
    fn bones_line(&self) -> Option<BoneLine> {
        let s = self
            .bones
            .iter()
            .map(|s| format!("{}{}", s.grammar_icon(), s.name.to_owned()))
            .collect::<Vec<String>>()
            .join(&format!(
                "{} ",
                nerd_font_symbols::cod::COD_ARROW_CIRCLE_RIGHT.purple()
            ))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        self.bones.last().map(|last| BoneLine {
            location: last.position,
            line: s,
        })
    }
}

impl Display for Bones {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self
            .bones
            .iter()
            .map(|s| format!("{}{}", s.grammar_icon(), s.name.to_owned()))
            .collect::<Vec<String>>()
            .join(&format!(
                "{} ",
                nerd_font_symbols::cod::COD_ARROW_CIRCLE_RIGHT.purple()
            ))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(last) = self.bones.last() {
            let s = format!(
                "{}:{:>4}:{:<3}: ",
                self.source_file.display().to_string().cyan(),
                last.position.row.to_string().bright_green(),
                last.position.column.to_string().bright_blue(),
            );
            f.write_str(&s)?;
        };

        f.write_str(&s)?;
        Ok(())
    }
}

struct Bone {
    name: String,
    grammar_name: String,
    position: Point,
}

impl Bone {
    fn grammar_icon(&self) -> String {
        match self.grammar_name.as_str() {
                            "method_declaration" | "function_item" | "function_definition" | "function_declarator" => {
                format!("{} ", nerd_font_symbols::md::MD_FUNCTION_VARIANT).red()
            }
            "namespace_definition" => {
                format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_NAMESPACE).red()
            }
            "class_specifier" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_CLASS).green(),
            "impl_item" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_CLASS).green(),
           "type_declaration"|  "struct_item" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_STRUCTURE).yellow(),
            "trait_item" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_INTERFACE).blue(),
            "mod_item" => format!("{} ", nerd_font_symbols::md::MD_CODE_BRACES_BOX).yellow(),
            "static_item" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_CONSTANT).cyan(),
            "const_item" => format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_CONSTANT).cyan(),
            _ => {
                info!("unknown grammar_name: {}", self.grammar_name);
                format!("{} ", nerd_font_symbols::cod::COD_SYMBOL_MISC).normal()
            }
        }
        .to_string()
    }
}

fn is_hidden_dir(dir: &Path) -> bool {
    if dir.file_name().is_some_and(|name| name.eq("target")) {
        return true;
    }

    match dir.file_name() {
        Some(name) => name.to_str().unwrap().starts_with("."),
        None => false,
    }
}
