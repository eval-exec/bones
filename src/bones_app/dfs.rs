use log::info;
use tree_sitter::{Parser, TreeCursor};

use crate::bones_app::app::Bones;

use super::{app::Bone, get_language};

impl Bones {
    pub(crate) fn dfs_run(&mut self) {
        let mut parser = Parser::new();
        if let Some(language) = get_language(self.source_file.as_path()) {
            parser.set_language(&language).unwrap();
            let tree = parser.parse(self.code_text(), None).expect("must get tree");
            let root = tree.root_node();
            // info!("root node: {}", root);
            let  root_cursor = root.walk();
            let  bones = Vec::new();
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
