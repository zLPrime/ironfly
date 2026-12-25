//! Anonymizes each `.json` file of a folder, with the options of Microsoft's tool:
//!
//! ```sh
//! cargo run --release --bin anonymize -- -i patients -o anonymous -c rules.json
//! ```
//!
//! Exits with 1 when a file has errors, and 2 when it can't start.

use ironfly_anonymizer::Rules;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

fn main() -> ExitCode {
    let started = start();
    let (rules, files, output) = match started {
        Ok(started) => started,
        Err(errors) => {
            errors.iter().for_each(|error| eprintln!("{error}"));
            return ExitCode::from(2);
        }
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let today = now.unwrap_or_default().as_secs() / 86_400;
    let mut code = ExitCode::SUCCESS;
    for file in files {
        let name = file.file_name().unwrap_or_default();
        if let Err(errors) = anonymize(&rules, &file, &output.join(name), today as i64) {
            code = ExitCode::from(1);
            for error in errors {
                eprintln!("{}: {error}", name.display());
            }
        }
    }
    code
}

/// The rules, the files to read, and the folder to write to.
fn start() -> Result<(Rules, Vec<PathBuf>, PathBuf), Vec<String>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (mut input, mut output, mut rules) = (None, None, None);
    let mut is_known = true;
    for pair in args.chunks(2) {
        match pair {
            [flag, value] if flag == "-i" => input = Some(value),
            [flag, value] if flag == "-o" => output = Some(value),
            [flag, value] if flag == "-c" => rules = Some(value),
            _ => is_known = false,
        }
    }
    let (true, Some(input), Some(output), Some(path)) = (is_known, input, output, rules) else {
        return Err(vec![
            "usage: anonymize -i <folder> -o <folder> -c <rules file>".into(),
        ]);
    };
    let failed = |path: &str| {
        let path = path.to_string();
        move |e: std::io::Error| vec![format!("{path}: {e}")]
    };
    let text = fs::read_to_string(path).map_err(failed(path))?;
    let rules = Rules::new(&text).map_err(|errors| {
        let lines = errors.iter().map(|e| format!("{path}: {e}"));
        lines.collect::<Vec<_>>()
    })?;
    let mut files = Vec::new();
    for entry in fs::read_dir(input).map_err(failed(input))? {
        let file = entry.map_err(failed(input))?.path();
        match file.extension().is_some_and(|e| e == "json") {
            true => files.push(file),
            false => eprintln!(
                "{}: left out, as it isn't .json",
                file.file_name().unwrap_or_default().display()
            ),
        }
    }
    if files.is_empty() {
        return Err(vec![format!("{input}: no .json files")]);
    }
    files.sort();
    fs::create_dir_all(output).map_err(failed(output))?;
    Ok((rules, files, output.into()))
}

fn anonymize(rules: &Rules, from: &Path, to: &Path, today: i64) -> Result<(), Vec<String>> {
    let failed = |e: std::io::Error| vec![e.to_string()];
    let text = fs::read_to_string(from).map_err(failed)?;
    let text = rules.anonymize(&text, today)?;
    // Fails if the file exists, such as when both folders are the same.
    let mut file = File::create_new(to).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(failed)
}
