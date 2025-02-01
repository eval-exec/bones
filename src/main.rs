use colored::Colorize;
use log::debug;
use std::{
    fmt::Display,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use tree_sitter::{Language, Parser, Point};

static CODE_TEXT: OnceLock<String> = OnceLock::new();
const FILE_PATH: &str =
    // "/home/exec/Projects/github.com/nervosnetwork/ckb/chain/src/verify.rs"
    "verify.rs";

fn code_text() -> &'static str {
    let code_text =
        CODE_TEXT.get_or_init(|| std::fs::read_to_string(FILE_PATH).expect("must read file"));
    code_text
}
fn bones_search(source_file: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let mut parser = Parser::new();
    let language_fn = tree_sitter_rust::LANGUAGE;
    let language = Language::new(language_fn);
    parser.set_language(&language)?;
    let tree = parser.parse(code_text(), None).expect("must get tree");
    // print to stdout raw fd;
    let root = tree.root_node();
    let mut root_cursor = root.walk();
    let mut bones = Bones {
        source_file,
        bones: Vec::new(),
    };
    cursor_traversal(&mut root_cursor, &mut bones);
    Ok(())
}

struct Bone {
    name: String,
    position: Point,
}

struct Bones {
    source_file: PathBuf,
    bones: Vec<Bone>,
}

impl Display for Bones {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self
            .bones
            .iter()
            .map(|s| s.name.to_owned())
            .collect::<Vec<String>>()
            .join("󰜴 ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(last) = self.bones.last() {
            let s = format!(
                "{}:{}:{}:",
                self.source_file.display(),
                last.position.row.to_string().green(),
                last.position.column.to_string().yellow(),
            );
            f.write_str(&s)?;
        };

        f.write_str(&s)?;
        Ok(())
    }
}

fn trim_body(node: tree_sitter::Node) -> Option<Bone> {
    debug!("trim_body");
    let node_body = node.child_by_field_name("body");
    if node_body.is_none() {
        return None;
    }
    match node_body {
        Some(node_body) => {
            let mut cursor = node_body.walk();
            let children = node.children(&mut cursor);
            children.for_each(|c| {
                debug!(
                    "child: {}: {}",
                    c.grammar_name(),
                    c.utf8_text(code_text().as_bytes()).unwrap()
                );
            });
            let fn_bone = code_text()[node.start_byte()..node_body.range().start_byte].to_string();
            let identifier_node = node.child_by_field_name("name");
            let position = match identifier_node {
                Some(identifier_node) => {
                    debug!(
                        "have identifier_nodename: {}, {},{}",
                        identifier_node.utf8_text(code_text().as_bytes()).unwrap(),
                        identifier_node.start_position(),
                        identifier_node.end_position()
                    );
                    identifier_node.start_position()
                }
                None => node.start_position(),
            };
            debug!("fn_bone: {}", fn_bone);
            let bone = Bone {
                name: fn_bone,
                position,
            };
            Some(bone)
        }
        None => {
            return None;
        }
    }
}

fn analyze_node(node: tree_sitter::Node, bones: &mut Bones) -> bool {
    if node.is_named() {
        if !node.grammar_name().ends_with("_item") {
            return false;
        }
        let mut pushed = false;
        if node.grammar_name().ends_with("_item") {
            if let Some(bone) = trim_body(node) {
                bones.bones.push(bone);
                pushed = true;
            }
        }
        if ["function_item", "impl_item"].contains(&node.grammar_name()) {
            println!("{}", bones);
        }
        // match node.grammar_name() {
        //     "function_item" => {
        //         // let bone = extract_function_bone(node);
        //         let bone = trim_body(node);
        //         bones.0.push(bone);
        //         pushed = true;
        //         println!("{}", bones);
        //     }
        //     "impl_item" => {
        //         let bone = trim_body(node);
        //         bones.0.push(bone);
        //         pushed = true;
        //     }
        //     _ => {}
        // }
        if pushed {
            true
        } else {
            false
        }
    } else {
        false
    }
}

fn cursor_traversal(cursor: &mut tree_sitter::TreeCursor, bones: &mut Bones) {
    loop {
        let node = cursor.node();
        let pushed = analyze_node(node, bones);

        let mut cursor_child = cursor.clone();
        if cursor_child.goto_first_child() {
            cursor_traversal(&mut cursor_child, bones);
        }
        if pushed {
            bones.bones.pop();
        }
        if !cursor.goto_next_sibling() {
            return;
        }
    }
}

fn main() {
    env_logger::init();
    // tags_search();
    let source_file = Path::new(FILE_PATH).to_path_buf();
    if let Err(err) = bones_search(source_file) {
        eprintln!("Error: {}", err);
        std::process::exit(1);
    }
}
