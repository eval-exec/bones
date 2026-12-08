use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::thread;

use anyhow::{anyhow, Context, Result};
use crossbeam_channel::{bounded, unbounded, Sender};

use super::bones_task::{parse_definitions, BonesTask, Definition};
use super::{is_supported_file, Cli};

const SKIP_DIRS: &[&str] = &["target", "node_modules", "vendor", "dist", "build"];

fn skip_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.starts_with('.') || SKIP_DIRS.contains(&name))
}

fn walk(path: &Path, cli: &Cli, tx: &Sender<BonesTask>) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("cannot stat {}", path.display()))?;

    // Do not follow symlinks: this avoids cycles and duplicate records.
    if metadata.file_type().is_symlink() {
        return Ok(());
    }

    if metadata.is_dir() {
        if skip_dir(path) {
            return Ok(());
        }
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(err) => {
                eprintln!("bones: cannot read {}: {err}", path.display());
                return Ok(());
            }
        };
        for entry in entries {
            match entry {
                Ok(entry) => {
                    if let Err(err) = walk(&entry.path(), cli, tx) {
                        eprintln!("bones: {err:#}");
                    }
                }
                Err(err) => eprintln!("bones: cannot read entry in {}: {err}", path.display()),
            }
        }
        return Ok(());
    }

    if metadata.is_file() && is_supported_file(path) {
        tx.send(BonesTask {
            source_file: path.to_owned(),
            cli: cli.clone(),
        })
        .map_err(|_| anyhow!("task receiver closed"))?;
    }
    Ok(())
}

pub fn run_index(cli: &Cli) -> Result<()> {
    let (task_tx, task_rx) = bounded::<BonesTask>(0);
    let (out_tx, out_rx) = unbounded::<String>();

    let writer = thread::spawn(move || -> io::Result<()> {
        let stdout = io::stdout();
        let mut out = BufWriter::new(stdout.lock());
        for chunk in out_rx {
            if let Err(err) = out.write_all(chunk.as_bytes()) {
                if err.kind() == io::ErrorKind::BrokenPipe {
                    std::process::exit(0);
                }
                return Err(err);
            }
        }
        out.flush()
    });

    let worker_count = std::cmp::max(1, num_cpus::get());
    let workers: Vec<_> = (0..worker_count)
        .map(|_| {
            let task_rx = task_rx.clone();
            let out_tx = out_tx.clone();
            thread::spawn(move || {
                while let Ok(task) = task_rx.recv() {
                    if let Err(err) = task.run(&out_tx) {
                        eprintln!("bones: {}: {err:#}", task.source_file.display());
                    }
                }
            })
        })
        .collect();
    drop(out_tx);

    for scoop in &cli.scoop {
        if let Err(err) = walk(scoop, cli, &task_tx) {
            eprintln!("bones: {err:#}");
        }
    }
    drop(task_tx);

    for worker in workers {
        if worker.join().is_err() {
            eprintln!("bones: worker thread panicked");
        }
    }

    match writer.join() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(err.into()),
        Err(_) => Err(anyhow!("writer thread panicked")),
    }
}

#[derive(Debug)]
struct Query {
    index: usize,
    original: String,
    line: usize,
    column: usize,
}

fn parse_query_line(line: &str) -> Option<(PathBuf, Query)> {
    let mut parts = line.rsplitn(3, ':');
    let last = parts.next()?;
    let second = parts.next()?;
    let third = parts.next();

    let (path, line_number, column) = match third {
        Some(path) => (
            PathBuf::from(path),
            second.parse::<usize>().ok()?,
            last.parse::<usize>().ok()?,
        ),
        None => (PathBuf::from(second), last.parse::<usize>().ok()?, 0),
    };

    if line_number == 0 {
        return None;
    }

    Some((
        path,
        Query {
            index: 0,
            original: line.to_owned(),
            line: line_number,
            column,
        },
    ))
}

fn enclosing_definition<'a>(
    definitions: &'a [Definition],
    line: usize,
    column: usize,
) -> Option<&'a Definition> {
    definitions
        .iter()
        .filter(|definition| {
            definition.start_line <= line && line <= definition.end_line
        })
        .filter(|definition| {
            (line > definition.start_line
                || column >= definition.start_column)
                && (line < definition.end_line
                    || column <= definition.end_column)
        })
        .min_by_key(|definition| {
            (
                definition.end_line - definition.start_line,
                definition.end_column.saturating_sub(definition.start_column),
            )
        })
}

pub fn run_query(_cli: &Cli) -> Result<()> {
    let stdin = io::stdin();
    let mut groups: BTreeMap<PathBuf, Vec<Query>> = BTreeMap::new();
    let mut ordered: Vec<Query> = Vec::new();

    for line in stdin.lock().lines() {
        let line = line.context("cannot read stdin")?;
        if line.trim().is_empty() {
            continue;
        }
        match parse_query_line(&line) {
            Some((path, mut query)) => {
                query.index = ordered.len();
                ordered.push(Query {
                    index: query.index,
                    original: query.original.clone(),
                    line: query.line,
                    column: query.column,
                });
                groups.entry(path).or_default().push(query);
            }
            None => eprintln!("bones: cannot parse query: {line}"),
        }
    }

    // The files are parsed once each, not once per query.
    let mut results: BTreeMap<usize, String> = BTreeMap::new();
    for (path, queries) in &groups {
        let definitions = match parse_definitions(path) {
            Ok(definitions) => definitions,
            Err(err) => {
                eprintln!("bones: {}: {err:#}", path.display());
                Vec::new()
            }
        };
        for query in queries {
            let name = enclosing_definition(&definitions, query.line, query.column)
                .map(|definition| definition.plain.clone())
                .unwrap_or_default();
            results.insert(query.index, name);
        }
    }

    // Preserve input order even though parsing is grouped by file.
    let mut out = BufWriter::new(io::stdout().lock());
    for query in &ordered {
        let name = results.get(&query.index).cloned().unwrap_or_default();
        writeln!(out, "{}\t{}", query.original, name)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(start_line: usize, end_line: usize, plain: &str) -> Definition {
        Definition {
            start_line,
            start_column: 0,
            end_line,
            end_column: 0,
            location_line: start_line,
            location_column: 0,
            display: plain.to_string(),
            plain: plain.to_string(),
        }
    }

    #[test]
    fn parses_query_with_column() {
        let (path, query) = parse_query_line("/tmp/a.rs:12:7").unwrap();
        assert_eq!(path, PathBuf::from("/tmp/a.rs"));
        assert_eq!(query.line, 12);
        assert_eq!(query.column, 7);
    }

    #[test]
    fn parses_query_without_column() {
        let (path, query) = parse_query_line("/tmp/a.rs:12").unwrap();
        assert_eq!(path, PathBuf::from("/tmp/a.rs"));
        assert_eq!(query.line, 12);
        assert_eq!(query.column, 0);
    }

    #[test]
    fn enclosing_definition_includes_the_signature_line() {
        let definitions = vec![Definition {
            start_line: 178,
            start_column: 4,
            end_line: 180,
            end_column: 1,
            location_line: 178,
            location_column: 12,
            display: "run_query".to_string(),
            plain: "run_query".to_string(),
        }];
        // A hit on `pub` is inside the definition even though it is
        // before the name column.
        assert!(enclosing_definition(&definitions, 178, 4).is_some());
        // A hit before the node starts is not.
        assert!(enclosing_definition(&definitions, 178, 3).is_none());
    }

    #[test]
    fn enclosing_definition_prefers_the_innermost_range() {
        let definitions = vec![
            definition(10, 30, "impl Outer"),
            definition(15, 20, "Outer.method"),
            definition(40, 45, "other"),
        ];
        let found = enclosing_definition(&definitions, 17, 0).unwrap();
        assert_eq!(found.plain, "Outer.method");
    }
}
