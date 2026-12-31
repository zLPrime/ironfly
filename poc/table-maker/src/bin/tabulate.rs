//! Makes one table of all resources in a folder, or in a file:
//!
//! ```sh
//! cargo run --release --bin tabulate -- -i patients -o names.csv -v names.json
//! ```
//!
//! A `.json` file has one resource, an `.ndjson` file one on each line. The table is CSV, or NDJSON if its name says so.
//! Exits with 1 when a resource has errors, and 2 when it can't start or write the table.

use ironfly_table_maker::View;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

/// Whether every resource went well.
fn run() -> Result<bool, String> {
    let args = std::env::args_os().skip(1).map(OsString::into_string);
    // None at all is wrong too.
    let args: Vec<_> = args.collect::<Result<_, _>>().unwrap_or_default();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let ["-i", input, "-o", output, "-v", view] = args[..] else {
        return Err(
            "usage: tabulate -i <file or folder> -o <table.csv or table.ndjson> -v <view file>"
                .into(),
        );
    };
    let failed = |path| move |e: io::Error| format!("{path}: {e}");
    let text = fs::read_to_string(view).map_err(failed(view))?;
    let view = View::new(&text).map_err(|e| format!("{view}: {e}"))?;
    let is_csv = extension(Path::new(output)) == "csv";
    if !is_csv && extension(Path::new(output)) != "ndjson" {
        return Err(format!("{output}: has to end in .csv or .ndjson"));
    }
    let files = files(Path::new(input)).map_err(failed(input))?;
    // Fails if the file exists.
    let mut table = BufWriter::new(File::create_new(output).map_err(failed(output))?);
    if is_csv {
        let header = view.csv_header();
        table.write_all(header.as_bytes()).map_err(failed(output))?;
    }
    let mut is_ok = true;
    for file in files {
        let name = file.file_name().unwrap_or_default().display();
        let is_list = extension(&file) == "ndjson";
        if !is_list && extension(&file) != "json" {
            eprintln!("{name}: left out, as it isn't .json or .ndjson");
            continue;
        }
        let texts = match texts(&file, is_list) {
            Ok(texts) => texts,
            Err(error) => {
                is_ok = false;
                eprintln!("{name}: {error}");
                continue;
            }
        };
        for (line, text) in (1..).zip(texts) {
            let text = text.map_err(|e| e.to_string());
            let text = text.and_then(|text| String::from_utf8(text).map_err(|e| e.to_string()));
            let rows = match &text {
                Ok(text) if is_list && text.trim().is_empty() => continue,
                Ok(text) => view.rows(text),
                Err(error) => Err(error.clone()),
            };
            match rows {
                Ok(rows) => {
                    let rows = if is_csv { rows.csv() } else { rows.ndjson() };
                    table.write_all(rows.as_bytes()).map_err(failed(output))?;
                }
                Err(error) => {
                    is_ok = false;
                    let line = if is_list {
                        format!(":{line}")
                    } else {
                        String::new()
                    };
                    eprintln!("{name}{line}: {error}");
                }
            }
        }
    }
    table.flush().map_err(failed(output))?;
    Ok(is_ok)
}

fn extension(file: &Path) -> &str {
    file.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
}

/// In order, so that two runs make the same table.
fn files(input: &Path) -> io::Result<Vec<PathBuf>> {
    if !input.is_dir() {
        return fs::metadata(input).map(|_| vec![input.into()]);
    }
    let files: io::Result<Vec<_>> = fs::read_dir(input)?.map(|f| Ok(f?.path())).collect();
    let mut files = files?;
    files.sort();
    Ok(files)
}

/// Each resource in a file. The lines of a list are read one at a time, as it can be larger than the memory.
fn texts(file: &Path, is_list: bool) -> io::Result<Box<dyn Iterator<Item = io::Result<Vec<u8>>>>> {
    Ok(match is_list {
        true => Box::new(BufReader::new(File::open(file)?).split(b'\n')),
        false => Box::new(std::iter::once(fs::read(file))),
    })
}
