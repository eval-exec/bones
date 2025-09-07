use crate::bones_app::icon::GarmmarIcon;
use colored::Colorize;
use log::{debug, error, info};
use std::path::Path;
use std::{
    fmt::Display,
    io::{BufWriter, Stdout, Write},
    path::PathBuf,
};
use tree_sitter::{Parser, Point, TreeCursor};

use super::{get_language, Cli};
pub struct BonesTask {
    pub source_file: PathBuf,
    pub cli: Cli,
}

impl BonesTask {
    pub fn run(&self) {
        let code_text = {
            match std::fs::read_to_string(self.source_file.clone()) {
                Ok(content) => content,
                Err(_err) => {
                    return;
                }
            }
        };
        // debug!("processing source_file: {}", self.source_file.display());

        let mut bones = Bones {
            source_file: self.source_file.clone(),
            code_text,
            bones: Vec::new(),
            lines: BonesLines::new(),
            cli: self.cli.clone(),
        };
        // bones.cursor_traversal(cursor, parent_node);
        bones.run();
        debug!("processed source_file: {}", self.source_file.display());
    }
}
pub(crate) struct Bones {
    pub(crate) source_file: PathBuf,
    pub(crate) code_text: String,
    pub(crate) bones: Vec<Bone>,
    pub(crate) lines: BonesLines,
    cli: Cli,
}

impl Bones {
    fn print(&mut self) {
        for line in &self.lines.lines {
            let mut line_row_len = (line.location.row + 1).to_string().len();
            if self.cli.column {
                line_row_len += line.location.column.to_string().len();
            }
            let source_file_len = self.source_file.display().to_string().len();
            let white_len =
                (self.cli.align as usize).saturating_sub(source_file_len + line_row_len);

            let path_terminator = if self.cli.null { b'\x00' } else { b':' } as char;
            self.lines
                .buf
                .write_all(
                    format!(
                        "{}{}{}",
                        self.source_file.display().to_string().cyan(),
                        path_terminator,
                        format!(
                            "{}:{}{}",
                            (line.location.row + 1)
                                .to_string()
                                .custom_color((120, 120, 120)),
                            {
                                if self.cli.column {
                                    format!(
                                        "{}:",
                                        line.location.column.to_string().custom_color((90, 90, 90))
                                    )
                                } else {
                                    "".to_string()
                                }
                            },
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
            let _ = self.lines.buf.write("\n".as_bytes()).unwrap();
        }
    }
}

pub struct BoneLine {
    location: Point,
    line: String,
}

pub struct BonesLines {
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
    pub(crate) fn code_text(&self) -> &[u8] {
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
                        c.grammar_name().to_string().icon(),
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
                "enum_item",
                // "impl_item",
                "const_item",
                "static_item",
                "struct_item",
                "trait_item",
            ]
            .contains(&node.grammar_name())
            {
                if let Some(line) = self.bones_line() {
                    self.lines.lines.push(line)
                }
            } else {
                info!(
                    "gramar_name ignore:{}: {}",
                    node.grammar_name(),
                    node.utf8_text(self.code_text()).unwrap()
                );
            }
            pushed
        } else {
            false
        }
    }
}

impl Bones {
    fn bones_line(&self) -> Option<BoneLine> {
        let s = self
            .bones
            .iter()
            .map(|s| format!("{}{}", s.grammar_name.icon(), s.name.to_owned()))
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
            .map(|s| format!("{}{}", s.grammar_name.icon(), s.name.to_owned()))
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

#[derive(Clone)]
pub(crate) struct Bone {
    name: String,
    grammar_name: String,
    position: Point,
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

impl Bones {
    pub(crate) fn dfs_run(&mut self) {
        let mut parser = Parser::new();
        if let Some(language) = get_language(self.source_file.as_path()) {
            parser.set_language(&language).unwrap();
            let tree = parser.parse(self.code_text(), None).expect("must get tree");
            let root = tree.root_node();
            // info!("root node: {}", root);
            let root_cursor = root.walk();
            let bones = Vec::new();
            self.dfs(root_cursor, bones);
            // self.cursor_traversal(&mut root_cursor, root);
            // self.print();
        } else {
            info!("language: {} not known", self.source_file.display());
        }
    }

    fn dfs(&mut self, cursor: TreeCursor, bones: Vec<Bone>) {
        let mut cursor = cursor.clone();

        let node = cursor.node();
        let grammar_name = node.grammar_name();
        let node_text = node.utf8_text(self.code_text()).unwrap();
        info!("depth: {} node: {}", cursor.depth(), grammar_name);

        loop {
            let mut cursor_child = cursor.clone();
            if cursor_child.goto_first_child() {
                self.dfs(cursor_child, bones.clone());
            } else {
                info!("node have no child");
            }
            if !cursor.goto_next_sibling() {
                info!("node have no next sibling");
                break;
            }
        }
    }
}
