//! Runs other software, by the commands of the tools file. `docs/test-stand.md` describes it.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

pub struct Tools {
    /// Each with its command.
    tools: Vec<(String, String)>,
    /// For the files of a run, which are deleted after it. So only one runs at a time.
    folder: Mutex<PathBuf>,
    /// How long one may run.
    seconds: u64,
}

impl Tools {
    pub fn new(file: &str, port: u16, seconds: u64) -> io::Result<Tools> {
        let text = fs::read_to_string(file)?;
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let tools = lines.filter_map(|line| line.split_once('|'));
        let tools = tools.map(|(name, command)| (name.trim().into(), command.trim().into()));
        // Not in the folder for temporary files, which others on this computer may read.
        let folder = std::env::current_dir()?.join(format!("target/page-{port}"));
        Ok(Tools {
            tools: tools.collect(),
            folder: Mutex::new(folder),
            seconds,
        })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.tools.iter().map(|(name, _)| name.as_str())
    }

    /// What the tool makes of `input`, or what it says is wrong.
    pub fn run(&self, name: &str, rules: &str, input: &str) -> Result<String, String> {
        let tool = self.tools.iter().find(|(n, _)| n == name);
        let (_, command) = tool.ok_or(format!("no tool {name}"))?;
        let folder = self.folder.lock().map_err(|e| e.to_string())?;
        let result = run(command, &folder, rules, input, self.seconds);
        // It can hold patient data.
        fs::remove_dir_all(&*folder).map_err(|e| format!("delete {}: {e}", folder.display()))?;
        result.map_err(|e| e.to_string())
    }
}

fn run(command: &str, folder: &Path, rules: &str, input: &str, seconds: u64) -> io::Result<String> {
    let [from, to, rules_file, log] =
        ["in", "out", "rules.json", "log.txt"].map(|name| folder.join(name));
    fs::create_dir_all(&from)?;
    fs::write(from.join("input.json"), input)?;
    fs::write(&rules_file, rules)?;
    // Split first, so that these paths can have spaces.
    let mut words = command.split_whitespace().map(|word| {
        word.replace("{input}", &from.to_string_lossy())
            .replace("{output}", &to.to_string_lossy())
            .replace("{rules}", &rules_file.to_string_lossy())
    });
    let program = words.next().unwrap_or_default();
    let mut tool = Command::new(&program);
    // Its errors go to a file, as a full pipe would block it.
    let tool = tool
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log)?);
    let mut tool = tool
        .spawn()
        .map_err(|e| io::Error::other(format!("{program}: {e}")))?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = tool.try_wait()? {
            break status;
        }
        if start.elapsed() >= Duration::from_secs(seconds) {
            tool.kill()?;
            tool.wait()?;
            let why = format!("took too long, so it was stopped after {seconds} s");
            return Err(io::Error::other(why));
        }
        thread::sleep(Duration::from_millis(20));
    };
    match fs::read_to_string(to.join("input.json")) {
        Ok(output) if status.success() => Ok(output),
        _ => {
            let log = fs::read(log)?;
            let log = String::from_utf8_lossy(&log);
            Err(io::Error::other(format!("{status}\n{}", log.trim())))
        }
    }
}
