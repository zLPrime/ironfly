//! Runs other software, by the commands of the tools file. `docs/test-stand.md` describes it.

use std::{
    fs::{self, DirBuilder, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

pub struct Tools {
    /// Each with its command.
    tools: Vec<(String, String)>,
    /// For the files of each run, which are deleted after it.
    folder: PathBuf,
    runs: AtomicU32,
}

const LIMIT: Duration = Duration::from_secs(60);

impl Tools {
    /// `port` is ours alone, so a folder named after it is too, even one left by a page that was stopped.
    pub fn new(file: &str, port: u16) -> io::Result<Tools> {
        let text = fs::read_to_string(file)?;
        let lines = text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let tools = lines.filter_map(|line| line.split_once('|'));
        let tools = tools.map(|(name, command)| (name.trim().into(), command.trim().into()));
        let folder = std::env::temp_dir().join(format!("ironfly-page-{port}"));
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        new_folder(&folder)?;
        Ok(Tools {
            tools: tools.collect(),
            folder,
            runs: AtomicU32::new(0),
        })
    }

    pub fn names(&self) -> Vec<&str> {
        self.tools.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// What the tool makes of `input`, or what it says is wrong, and the time that its process took.
    pub fn run(&self, name: &str, rules: &str, input: &str) -> (Result<String, String>, Duration) {
        let Some((_, command)) = self.tools.iter().find(|(n, _)| n == name) else {
            return (Err(format!("no tool {name}")), Duration::ZERO);
        };
        let number = self.runs.fetch_add(1, Ordering::Relaxed);
        let folder = Folder(self.folder.join(number.to_string()));
        let mut time = Duration::ZERO;
        let result = run(command, &folder.0, rules, input, &mut time);
        (result, time)
    }
}

/// Deleted at the end, whatever happened.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            eprintln!("{} may still hold patient data: {e}", self.0.display());
        }
    }
}

fn run(
    command: &str,
    folder: &Path,
    rules: &str,
    input: &str,
    time: &mut Duration,
) -> Result<String, String> {
    let failed = |e: io::Error| format!("{}: {e}", folder.display());
    let [from, to, rules_file, log] =
        ["in", "out", "rules.json", "log.txt"].map(|n| folder.join(n));
    new_folder(folder).map_err(failed)?;
    fs::create_dir(&from).map_err(failed)?;
    fs::write(from.join("input.json"), input).map_err(failed)?;
    fs::write(&rules_file, rules).map_err(failed)?;
    let log_file = File::create(&log).map_err(failed)?;

    // Split first, so that a path can have spaces.
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or_default();
    let words = words.map(|word| {
        let word = word.replace("{input}", &from.to_string_lossy());
        let word = word.replace("{output}", &to.to_string_lossy());
        word.replace("{rules}", &rules_file.to_string_lossy())
    });
    let start = Instant::now();
    let mut process = Command::new(program)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file)
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let status = loop {
        if let Some(status) = process.try_wait().map_err(failed)? {
            break status;
        }
        if start.elapsed() > LIMIT {
            process
                .kill()
                .and_then(|()| process.wait())
                .map_err(failed)?;
            return Err(format!("stopped after {} s", LIMIT.as_secs()));
        }
        thread::sleep(Duration::from_millis(2));
    };
    *time = start.elapsed();
    match fs::read_to_string(to.join("input.json")) {
        Ok(output) if status.success() => Ok(output),
        _ => {
            let log = fs::read(&log).map_err(failed)?;
            let log = String::from_utf8_lossy(&log);
            Err(match log.trim() {
                "" => format!("no result, {status}"),
                log => log.into(),
            })
        }
    }
}

/// Only for this user. On Windows, the folder for temporary files already is.
fn new_folder(path: &Path) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}
