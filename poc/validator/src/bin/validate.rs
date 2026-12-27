//! Checks each `.json` file of a folder, or one file, and prints what is wrong with it:
//!
//! ```sh
//! cargo run --release --bin validate -- -i patients -o outcomes
//! ```
//!
//! With `-o`, it also writes an OperationOutcome for each. With `-tx https://tx.fhir.org/r4`, it asks that server about
//! the codes R4 doesn't list, using the program `curl`. Only codes and their code systems are sent.
//!
//! Exits with 1 when a file has errors, and 2 when it can't start or the server fails.

use ironfly_validator::{Answers, Issue, outcome, requests, validate};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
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
    let (args, server) = match &args[..] {
        [args @ .., "-tx", server] => (args, Some(server)),
        args => (args, None),
    };
    let (input, output) = match *args {
        ["-i", input] => (input, None),
        ["-i", input, "-o", output] => (input, Some(Path::new(output))),
        _ => return Err("usage: validate -i <file or folder> [-o <folder>] [-tx <server>]".into()),
    };
    let files = files(Path::new(input)).map_err(|e| format!("{input}: {e}"))?;
    let answers = match server {
        Some(server) => ask(server.trim_end_matches('/'), &files)?,
        None => Answers::default(),
    };
    if let Some(output) = output {
        fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    }
    let mut is_ok = true;
    for file in files {
        let name = file.file_name().unwrap_or_default();
        if !is_json(&file) {
            eprintln!("{}: left out, as it isn't .json", name.display());
            continue;
        }
        let to = output.map(|folder| folder.join(name));
        match check(&file, to.as_deref(), &answers) {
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

fn is_json(file: &Path) -> bool {
    file.extension().is_some_and(|e| e == "json")
}

/// Asks first about all files, so that each question is asked once.
fn ask(server: &str, files: &[PathBuf]) -> Result<Answers, String> {
    let mut answers = Answers::default();
    let files = files.iter().filter(|file| is_json(file));
    // One that can't be read is reported later.
    let questions = answers.questions(files.filter_map(|file| fs::read_to_string(file).ok()));
    for request in requests(&questions)? {
        let url = format!("{server}/{}", request.path);
        let response = post(&url, &request.body).map_err(|e| format!("{url}: {e}"))?;
        let result = answers.read(&request, &response);
        result.map_err(|e| format!("{url}: {e}"))?;
    }
    Ok(answers)
}

fn post(url: &str, body: &str) -> Result<String, String> {
    let mut command = Command::new("curl");
    // Without `~/.curlrc`, which could add a name or a password. That must come first.
    command.args(["--disable", "--silent", "--show-error", "--fail"]);
    command.args(["--max-time", "120", "--data-binary", "@-"]);
    command.args(["--header", "Content-Type: application/fhir+json"]);
    command.args(["--header", "Accept: application/fhir+json"]);
    command.args(["--url", url]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let child = command.stderr(Stdio::piped()).spawn();
    let mut child = child.map_err(|e| format!("can't run curl: {e}"))?;
    // `take` closes it afterwards, so that curl sends.
    let sent = child
        .stdin
        .take()
        .map(|mut to| to.write_all(body.as_bytes()));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    sent.transpose().map_err(|e| e.to_string())?;
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn check(from: &Path, to: Option<&Path>, answers: &Answers) -> std::io::Result<Vec<Issue>> {
    let issues = validate(&fs::read_to_string(from)?, answers);
    if let Some(to) = to {
        // Fails if the file exists, such as when both folders are the same.
        File::create_new(to)?.write_all(outcome(&issues).as_bytes())?;
    }
    Ok(issues)
}
