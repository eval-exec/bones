use colored::{ColoredString, Colorize};
use log::debug;
use std::{fmt::Display, path::PathBuf};
use tree_sitter::{Language, Parser, Point};

pub struct BonesApp {
    scoop: Vec<PathBuf>,
}

impl BonesApp {
    pub fn new(scoop: Vec<PathBuf>) -> Self {
        Self { scoop }
    }

    pub fn run(&self) {
        self.scoop.iter().for_each(|scoop| {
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
    }

    fn bones_search_dir(&self, dir: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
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

        if !source_file.display().to_string().ends_with("rs") {
            return Ok(());
        }
        let mut parser = Parser::new();
        let language_fn = tree_sitter_rust::LANGUAGE;
        let language = Language::new(language_fn);
        let mut bones = Bones {
            source_file,
            bones: Vec::new(),
        };
        parser.set_language(&language)?;
        let tree = parser
            .parse(bones.code_text(), None)
            .expect("must get tree");
        // print to stdout raw fd;
        let root = tree.root_node();
        let mut root_cursor = root.walk();
        cursor_traversal(&mut root_cursor, &mut bones);
        Ok(())
    }
}

struct Bone {
    name: String,
    grammar_name: String,
    position: Point,
}

impl Bone {
    fn grammar_icon(&self) -> ColoredString {
        match self.grammar_name.as_str() {
            "function_item" => nerd_font_symbols::md::MD_FUNCTION.green(),
            "impl_item" => nerd_font_symbols::cod::COD_SYMBOL_CLASS.blue(),
            _ => "".normal(),
        }
    }
}

struct Bones {
    source_file: PathBuf,
    bones: Vec<Bone>,
}

impl Bones {
    fn code_text(&self) -> String {
        match std::fs::read_to_string(self.source_file.clone()) {
            Ok(content) => content,
            Err(err) => {
                panic!("must read {} file: {}", self.source_file.display(), err)
            }
        }
    }

    fn trim(&self, node: tree_sitter::Node) -> Option<Bone> {
        self.trim_body(node)
    }

    fn trim_body(&self, node: tree_sitter::Node) -> Option<Bone> {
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
                        c.utf8_text(self.code_text().as_bytes()).unwrap()
                    );
                });
                let fn_bone =
                    self.code_text()[node.start_byte()..node_body.range().start_byte].to_string();
                let identifier_node = node.child_by_field_name("name");
                let position = match identifier_node {
                    Some(identifier_node) => {
                        debug!(
                            "have identifier_nodename: {}, {},{}",
                            identifier_node
                                .utf8_text(self.code_text().as_bytes())
                                .unwrap(),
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
                    grammar_name: node.grammar_name().to_string(),
                    position,
                };
                Some(bone)
            }
            None => {
                return None;
            }
        }
    }
}

impl Display for Bones {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self
            .bones
            .iter()
            .map(|s| format!("[{}]{}", s.grammar_icon(), s.name.to_owned()))
            .collect::<Vec<String>>()
            .join(&format!(
                "{} ",
                nerd_font_symbols::cod::COD_ARROW_CIRCLE_RIGHT
            ))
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

fn analyze_node(node: tree_sitter::Node, bones: &mut Bones) -> bool {
    if node.is_named() {
        if !node.grammar_name().ends_with("_item") {
            return false;
        }
        let mut pushed = false;
        if node.grammar_name().ends_with("_item") {
            if let Some(bone) = bones.trim(node) {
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
