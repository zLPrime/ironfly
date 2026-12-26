//! Checks each `.json` file of a folder, or one file, and prints what is wrong with it:
//!
//! ```sh
//! cargo run --release --bin validate -- -i patients -o outcomes
//! ```
//!
//! With `-o`, it also writes an OperationOutcome for each. Exits with 1 when a file has errors, and 2 when it can't start.

use ironfly_validator::{Answers, Issue, outcome, validate};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::Write,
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

/// Whether every file is valid.
fn run() -> Result<bool, String> {
    let args = std::env::args_os().skip(1).map(OsString::into_string);
    // None at all is wrong too.
    let args: Vec<_> = args.collect::<Result<_, _>>().unwrap_or_default();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (input, output) = match args[..] {
        ["-i", input] => (input, None),
        ["-i", input, "-o", output] => (input, Some(Path::new(output))),
        _ => return Err("usage: validate -i <file or folder> [-o <folder>]".into()),
    };
    let files = files(Path::new(input)).map_err(|e| format!("{input}: {e}"))?;
    if let Some(output) = output {
        fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    }
    let mut is_ok = true;
    for file in files {
        let name = file.file_name().unwrap_or_default();
        if file.extension().is_none_or(|e| e != "json") {
            eprintln!("{}: left out, as it isn't .json", name.display());
            continue;
        }
        let to = output.map(|folder| folder.join(name));
        match check(&file, to.as_deref()) {
            Ok(issues) => {
                is_ok &= !issues.iter().any(Issue::is_error);
                for issue in issues {
                    println!("{}: {issue}", name.display());
                }
            }
            Err(error) => {
                is_ok = false;
                eprintln!("{}: {error}", name.display());
            }
        }
    }
    Ok(is_ok)
}

/// In order, so that two runs print the same.
fn files(input: &Path) -> std::io::Result<Vec<PathBuf>> {
    if !fs::metadata(input)?.is_dir() {
        return Ok(vec![input.into()]);
    }
    let files = fs::read_dir(input)?.map(|file| file.map(|file| file.path()));
    let mut files = files.collect::<Result<Vec<_>, _>>()?;
    files.sort();
    Ok(files)
}

fn check(from: &Path, to: Option<&Path>) -> std::io::Result<Vec<Issue>> {
    let issues = validate(&fs::read_to_string(from)?, &Answers::default());
    if let Some(to) = to {
        // Fails if the file exists, such as when both folders are the same.
        File::create_new(to)?.write_all(outcome(&issues).as_bytes())?;
    }
    Ok(issues)
}
