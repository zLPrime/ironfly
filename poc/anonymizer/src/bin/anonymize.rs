//! Anonymizes each `.json` file of a folder, with the options of Microsoft's tool, in this order:
//!
//! ```sh
//! cargo run --release --bin anonymize -- -i patients -o anonymous -c rules.json
//! ```
//!
//! Exits with 1 when a file has errors, and 2 when it can't start.

use ironfly_anonymizer::Rules;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::Write,
    path::Path,
    process::ExitCode,
    time::UNIX_EPOCH,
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

/// Whether every file went well.
fn run() -> Result<bool, String> {
    let args = std::env::args_os().skip(1).map(OsString::into_string);
    // None at all is wrong too.
    let args: Vec<_> = args.collect::<Result<_, _>>().unwrap_or_default();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let ["-i", input, "-o", output, "-c", rules] = args[..] else {
        return Err("usage: anonymize -i <folder> -o <folder> -c <rules file>".into());
    };
    let failed = |path| move |e| format!("{path}: {e}");
    let text = fs::read_to_string(rules).map_err(failed(rules))?;
    let rules = Rules::new(&text).map_err(|e| format!("{rules}: {e}"))?;
    let files = fs::read_dir(input).map_err(failed(input))?;
    fs::create_dir_all(output).map_err(failed(output))?;
    let mut is_ok = true;
    for file in files {
        let file = file.map_err(failed(input))?;
        let name = file.file_name();
        let to = Path::new(output).join(&name);
        if file.path().extension().is_none_or(|e| e != "json") {
            eprintln!("{}: left out, as it isn't .json", name.display());
        } else if let Err(error) = anonymize(&rules, &file.path(), &to) {
            is_ok = false;
            eprintln!("{}: {error}", name.display());
        }
    }
    Ok(is_ok)
}

fn anonymize(rules: &Rules, from: &Path, to: &Path) -> Result<(), String> {
    let text = fs::read_to_string(from).map_err(|e| e.to_string())?;
    let today = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() / 86_400;
    let text = rules.anonymize(&text, today as i64)?;
    // Fails if the file exists, such as when both folders are the same.
    let file = File::create_new(to).and_then(|mut file| file.write_all(text.as_bytes()));
    file.map_err(|e| e.to_string())
}
