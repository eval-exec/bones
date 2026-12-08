use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use colored::Colorize;
use crossbeam_channel::Sender;
use log::{debug, warn};
use tree_sitter::{Node, Parser, Point};

use crate::bones_app::icon::GarmmarIcon;

use super::{get_language, Cli};

#[derive(Clone, Debug)]
pub struct Definition {
    /// Start of the whole definition node, used for containment.
    pub start_line: usize,
    pub start_column: usize,
    /// End of the whole definition node.
    pub end_line: usize,
    pub end_column: usize,
    /// Position of the definition's name, used for output.
    pub location_line: usize,
    pub location_column: usize,
    pub display: String,
    pub plain: String,
}

pub struct BonesTask {
    pub source_file: PathBuf,
    pub cli: Cli,
}

impl BonesTask {
    pub fn run(&self, output: &Sender<String>) -> Result<()> {
        let definitions = parse_definitions(&self.source_file)?;
        if definitions.is_empty() {
            return Ok(());
        }

        let mut chunk = String::new();
        for definition in &definitions {
            chunk.push_str(&format_definition(
                &self.source_file,
                definition,
                &self.cli,
            ));
        }
        output
            .send(chunk)
            .map_err(|_| anyhow!("output receiver closed"))?;
        Ok(())
    }
}

fn format_definition(path: &Path, definition: &Definition, cli: &Cli) -> String {
    let path = path.display().to_string();
    let source_file_len = path.chars().count();
    let line = definition.location_line.to_string();
    let column = definition.location_column.to_string();
    let location_len = line.len() + if cli.column { column.len() + 1 } else { 0 };
    let padding =
        (cli.align as usize).saturating_sub(source_file_len + location_len);
    let path_terminator = if cli.null { '\0' } else { ':' };

    let line = line.custom_color((120, 120, 120));
    let location = if cli.column {
        format!("{}:{}:", line, column.custom_color((90, 90, 90)))
    } else {
        format!("{line}:")
    };

    format!(
        "{}{}{}{}{}\n",
        path.cyan(),
        path_terminator,
        location,
        " ".repeat(padding),
        definition.display
    )
}

pub fn parse_definitions(path: &Path) -> Result<Vec<Definition>> {
    let code = fs::read(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let language =
        get_language(path).ok_or_else(|| anyhow!("unsupported file type"))?;

    let mut parser = Parser::new();
    parser
        .set_language(&language)
        .with_context(|| format!("cannot set language for {}", path.display()))?;
    let tree = parser
        .parse(&code, None)
        .ok_or_else(|| anyhow!("tree-sitter parse failed"))?;

    let mut bones = Bones {
        path,
        code: &code,
        stack: Vec::new(),
        definitions: Vec::new(),
    };
    bones.walk(tree.root_node(), 0);
    Ok(bones.definitions)
}

struct Bone {
    name: String,
    short_name: String,
    grammar_name: String,
    position: Point,
}

struct Bones<'a> {
    path: &'a Path,
    code: &'a [u8],
    stack: Vec<Bone>,
    definitions: Vec<Definition>,
}

impl Bones<'_> {
    fn walk(&mut self, node: Node<'_>, depth: usize) {
        if depth > 1024 {
            warn!(
                "{}: syntax tree is too deep at {}",
                self.path.display(),
                node.start_position()
            );
            return;
        }

        let pushed = if node.is_named() {
            self.analyze_node(node)
        } else {
            false
        };

        let child_count = node.child_count();
        for index in 0..child_count {
            if let Some(child) = node.child(index) {
                self.walk(child, depth + 1);
            }
        }

        if pushed {
            self.stack.pop();
        }
    }

    fn analyze_node(&mut self, node: Node<'_>) -> bool {
        let grammar_name = node.kind().to_string();
        if !is_candidate(&grammar_name) {
            return false;
        }

        let Some(bone) = self.make_bone(node) else {
            return false;
        };
        self.stack.push(bone);

        if is_output_kind(&grammar_name) {
            let display = self.chain_display();
            let plain = self.chain_plain();
            let last = self
                .stack
                .last()
                .expect("the definition was just pushed");
            let start = node.start_position();
            let end = node.end_position();
            self.definitions.push(Definition {
                start_line: start.row + 1,
                start_column: start.column,
                end_line: end.row + 1,
                end_column: end.column,
                location_line: last.position.row + 1,
                location_column: last.position.column,
                display,
                plain,
            });
        }

        true
    }

    fn make_bone(&self, node: Node<'_>) -> Option<Bone> {
        let mut body = node.child_by_field_name("body");
        if body.is_none() {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                if matches!(
                    child.kind(),
                    "declaration_list"
                        | "block"
                        | "class_body"
                        | "statement_block"
                        | "field_declaration_list"
                ) {
                    body = Some(child);
                    break;
                }
            }
        }
        if body.is_none() && !allows_no_body(node.kind()) {
            debug!("skip node without body: {}", node.kind());
            return None;
        }

        let bone_end = body.map_or(node.end_byte(), |body| body.start_byte());
        let name = self.text(node.start_byte(), bone_end).trim().to_string();
        let (short_name, position) = self.name_and_position(node);
        Some(Bone {
            name,
            short_name,
            grammar_name: node.kind().to_string(),
            position,
        })
    }

    fn name_and_position(&self, node: Node<'_>) -> (String, Point) {
        if node.kind() == "impl_item" {
            if let Some(type_node) = node.child_by_field_name("type") {
                return (
                    self.text(type_node.start_byte(), type_node.end_byte())
                        .trim()
                        .to_string(),
                    type_node.start_position(),
                );
            }
        }

        if let Some((name, position)) = self.field_name(node) {
            return (name, position);
        }

        let name = self
            .text(node.start_byte(), node.end_byte())
            .trim()
            .to_string();
        let short = if node.kind() == "impl_item" {
            impl_short_name(&name)
        } else {
            name
        };
        (short, node.start_position())
    }

    fn field_name(&self, node: Node<'_>) -> Option<(String, Point)> {
        if let Some(name_node) = node.child_by_field_name("name") {
            if let Ok(name) = name_node.utf8_text(self.code) {
                return Some((name.to_string(), name_node.start_position()));
            }
        }

        if let Some(declarator) = node.child_by_field_name("declarator") {
            if let Some(found) = self.field_name(declarator) {
                return Some(found);
            }
        }
        None
    }

    fn text(&self, start: usize, end: usize) -> String {
        std::str::from_utf8(&self.code[start..end])
            .unwrap_or("")
            .to_string()
    }

    fn chain_display(&self) -> String {
        let separator = format!(
            "{} ",
            nerd_font_symbols::cod::COD_ARROW_CIRCLE_RIGHT.purple()
        );
        self.stack
            .iter()
            .map(|bone| format!("{}{}", bone.grammar_name.icon(), bone.name))
            .collect::<Vec<_>>()
            .join(&separator)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn chain_plain(&self) -> String {
        let parts: Vec<&str> = self
            .stack
            .iter()
            .map(|bone| bone.short_name.trim())
            .filter(|name| !name.is_empty())
            .collect();
        parts.join(".")
    }
}

fn is_candidate(kind: &str) -> bool {
    kind.ends_with("_item")
        || kind.ends_with("declaration")
        || kind.ends_with("_declarator")
        || kind.ends_with("_specifier")
        || kind.ends_with("_definition")
        || matches!(kind, "method" | "class" | "module" | "function")
}

fn is_output_kind(kind: &str) -> bool {
    matches!(
        kind,
        "function_definition"
            | "function_declarator"
            | "field_declarator"
            | "class_specifier"
            | "struct_specifier"
            | "enum_specifier"
            | "type_definition"
            | "type_declaration"
            | "method_declaration"
            | "function_item"
            | "enum_item"
            | "const_item"
            | "static_item"
            | "struct_item"
            | "trait_item"
            | "type_item"
            | "mod_item"
            | "macro_definition"
            | "union_item"
            | "class_definition"
            | "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "constructor_declaration"
            | "method_definition"
            | "function_declaration"
    )
}

fn allows_no_body(kind: &str) -> bool {
    matches!(
        kind,
        "const_item"
            | "static_item"
            | "function_declarator"
            | "field_declarator"
            | "type_declaration"
            | "type_item"
            | "mod_item"
            | "macro_definition"
    )
}

fn impl_short_name(name: &str) -> String {
    let name = name.trim();
    if let Some(index) = name.rfind(" for ") {
        return name[index + 5..].trim().to_string();
    }
    let mut name = name.strip_prefix("impl").unwrap_or(name).trim();
    if name.starts_with('<') {
        if let Some(end) = name.find('>') {
            name = name[end + 1..].trim();
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rust_definitions_with_ranges() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/test.rs");
        let definitions = parse_definitions(&path).unwrap();
        assert!(definitions.iter().any(|definition| definition.plain.ends_with("f1")));
        assert!(definitions.iter().any(|definition| definition.plain.ends_with("f2")));
        assert!(definitions
            .iter()
            .all(|definition| definition.start_line <= definition.end_line));
    }
}
