use crossbeam_channel::select;
use crossbeam_channel::{Receiver, Sender};
use log::error;
use std::{
    path::PathBuf,
    thread::JoinHandle,
};

use crate::bones_app::bones_task::*;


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

        let bones_task = BonesTask {
            source_file,
            cli: self.cli.clone(),
        };
        self.sender.send(bones_task).expect("must send bones_task");
        Ok(())
    }
}
