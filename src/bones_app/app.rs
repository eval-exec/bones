use colored::{ColoredString, Colorize};
use crossbeam_channel::{select, select_biased};
use crossbeam_channel::{Receiver, Sender};
use log::{debug, error};
use std::{
    fmt::Display,
    io::{BufWriter, Stdout, Write},
    path::PathBuf,
    thread::JoinHandle,
};
use tree_sitter::{Language, Parser, Point};

#[derive(Clone)]
pub struct BonesApp {
    scoop: Vec<PathBuf>,
    sender: Sender<BonesTask>,
    receiver: Receiver<BonesTask>,
}

impl BonesApp {
    pub fn new(scoop: Vec<PathBuf>) -> Self {
        let (sender, receiver) = crossbeam_channel::unbounded::<BonesTask>();
        Self {
            scoop,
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
                    let x = select!(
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
                stop_tx.send(());
            }
        })
    }

    pub fn run(&self) {
        let (stop_tx, stop_rx) = crossbeam_channel::bounded::<()>(1);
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

        if !source_file.display().to_string().ends_with("rs") {
            return Ok(());
        }
        let bones_task = BonesTask { source_file };
        self.sender.send(bones_task).expect("must send bones_task");
        // bones_task.run();
        Ok(())
    }
}

struct BonesTask {
    source_file: PathBuf,
}

impl BonesTask {
    fn run(&self) {
        let mut bones = Bones {
            source_file: self.source_file.clone(),
            bones: Vec::new(),
            buf: BufWriter::new(std::io::stdout()),
        };
        bones.run();
    }
}

struct Bones {
    source_file: PathBuf,
    bones: Vec<Bone>,
    buf: BufWriter<Stdout>,
}

impl Bones {
    fn run(&mut self) {
        let mut parser = Parser::new();
        let language_fn = tree_sitter_rust::LANGUAGE;
        let language = Language::new(language_fn);
        parser.set_language(&language).unwrap();
        let tree = parser.parse(self.code_text(), None).expect("must get tree");
        // print to stdout raw fd;
        let root = tree.root_node();
        let mut root_cursor = root.walk();
        self.cursor_traversal(&mut root_cursor);
    }
    fn code_text(&self) -> String {
        match std::fs::read_to_string(self.source_file.clone()) {
            Ok(content) => content,
            Err(err) => {
                panic!("must read {} file: {}", self.source_file.display(), err)
            }
        }
    }

    fn trim(&mut self, node: tree_sitter::Node) -> Option<Bone> {
        self.trim_body(node)
    }

    fn trim_body(&mut self, node: tree_sitter::Node) -> Option<Bone> {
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

    fn cursor_traversal(&mut self, cursor: &mut tree_sitter::TreeCursor) {
        loop {
            let node = cursor.node();
            let pushed = self.analyze_node(node);

            let mut cursor_child = cursor.clone();
            if cursor_child.goto_first_child() {
                self.cursor_traversal(&mut cursor_child);
            }
            if pushed {
                self.bones.pop();
            }
            if !cursor.goto_next_sibling() {
                return;
            }
        }
    }

    fn analyze_node(&mut self, node: tree_sitter::Node) -> bool {
        if node.is_named() {
            if !node.grammar_name().ends_with("_item") {
                return false;
            }
            let mut pushed = false;
            if node.grammar_name().ends_with("_item") {
                if let Some(bone) = self.trim(node) {
                    self.bones.push(bone);
                    pushed = true;
                }
            }
            if ["function_item", "impl_item"].contains(&node.grammar_name()) {
                let f = format!("{}\n", self);
                self.buf.write(f.as_bytes()).expect("must write to stdout");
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
