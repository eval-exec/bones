use std::cell::LazyCell;

use tree_sitter::{Language, Parser};

// a lazy static file

const code_text: LazyCell<String> = LazyCell::new(|| {
    let file_path = "/home/exec/Projects/github.com/nervosnetwork/ckb/chain/src/verify.rs";
    std::fs::read_to_string(file_path).expect("must read file")
});

fn bones_search() -> Result<(), Box<dyn std::error::Error>> {
    let mut parser = Parser::new();
    let language_fn = tree_sitter_rust::LANGUAGE;
    let language = Language::new(language_fn);
    parser.set_language(&language)?;
    let tree = parser.parse(&*code_text, None).expect("must get tree");
    // print to stdout raw fd;
    let root = tree.root_node();
    let mut root_cursor = root.walk();
    cursor_traversal(&mut root_cursor, 0);
    Ok(())
}

const total_prefix: usize = 100;

fn print_node(node: tree_sitter::Node, depth: usize) {
    if node.is_named() {
        match node.grammar_name() {
            "line_comment" => return,
            _ => {}
        }
        for _ in 0..depth {
            print!("    ");
        }
        let grammaer_name_length = node.grammar_name().len();
        print!("{}|", node.grammar_name());

        let prefix = total_prefix - grammaer_name_length - depth * 4;
        for _ in 0..prefix {
            print!(" ");
        }

        print!("{},", node.start_byte());
        print!("{},", node.end_byte());
        let code = (*code_text).clone();
        let node_text = node.utf8_text(code.as_bytes()).expect("read code text");
        print!("       {}", node_text);
        println!();
    }
}

fn cursor_traversal(cursor: &mut tree_sitter::TreeCursor, depth: usize) {
    loop {
        let node = cursor.node();
        print_node(node, depth);

        let mut cursor_child = cursor.clone();
        if cursor_child.goto_first_child() {
            cursor_traversal(&mut cursor_child, depth + 1);
        }

        if !cursor.goto_next_sibling() {
            return;
        }
    }
}

// fn traversal(node: tree_sitter::Node, depth: usize) {
//     for _ in 0..depth {
//         eprint!("    ");
//     }

//     println!("{}: {}", node.is_named(), node.grammar_name(),);

//     let mut cursor = node.walk();
//     loop {
//         cursor.depth()
//         node.children(cursor)
//         node.child_with_descendant(descendant)

//         children.for_each(|node| {
//             traversal(node, depth + 1);
//         });
//         if !cursor.goto_next_sibling() {
//             return;
//         }
//     }
// }

fn tags_search() {
    let language_fn = tree_sitter_rust::LANGUAGE;
    let language = Language::new(language_fn);
    let tags_configuration =
        tree_sitter_tags::TagsConfiguration::new(language, tree_sitter_rust::TAGS_QUERY, "")
            .expect("mut get rust tags");
    let mut context = tree_sitter_tags::TagsContext::new();

    let code = (*code_text).clone();
    let (tags, _rb) = context
        .generate_tags(&tags_configuration, code.as_bytes(), None)
        .expect("must generate tags");
    tags.for_each(|tag_result| match tag_result {
        Ok(tag) => {
            if !tag.is_definition {
                return;
            }

            let syntax_tag_name = tags_configuration.syntax_type_name(tag.syntax_type_id);
            print!("{},", syntax_tag_name);

            print!("code_range: {:?} ", tag.range);
            print!("span: {:?}", tag.span);
            let name_range = &code[tag.name_range.start..tag.name_range.end];
            print!("name: {} ", name_range);
            let line_range = &code[tag.line_range.start..tag.line_range.end];
            print!("line_ragne: {} ", line_range);
            // let code_range = &code[tag.range.start..tag.range.end];

            println!();
        }
        Err(err) => {
            eprintln!("Error: {}", err);
        }
    });
}

fn main() {
    tags_search();
    // if let Err(err) = bones_search() {
    //     eprintln!("Error: {}", err);
    //     std::process::exit(1);
    // }
}
