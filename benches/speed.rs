//! `cargo bench` times one resource, a large Bundle and NDJSON, and checks the targets in `docs/test-stand.md`.
//! `cargo bench --bench speed -- --against target/base` compares with another checkout instead, and fails if this one is slower.
//! It reads Synthea's sample patients, which `dotnet run tests/examples.cs` downloads.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use std::{
    fs, hint,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

const SYNTHEA: &str = "target/synthea/synthea_sample_data_fhir_r4_nov2021/fhir";
const MB: f64 = 1e6;

const ROUNDS: usize = 10;
/// Percent. The same code differs from itself by up to 5% on a quiet machine: docs/test-stand.md.
const LIMIT: f64 = 10.0;

fn main() -> ExitCode {
    // Cargo adds `--bench`.
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|a| a != "--bench")
        .collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => check_targets(),
        ["--against", base] => compare(Path::new(base)),
        ["--measure", file] => {
            let Sample { parse, write, peak } = measure(Path::new(file));
            println!("{parse} {write} {peak}");
            ExitCode::SUCCESS
        }
        _ => panic!("unknown arguments: {args:?}"),
    }
}

fn check_targets() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = prepare(root);
    let [patient, bundle, lines] = files.each_ref().map(|file| {
        let samples: Vec<_> = (0..5).map(|_| sample(root, file)).collect();
        let median_of = |value: fn(&Sample) -> f64| median(samples.iter().map(value).collect());
        Sample {
            parse: median_of(|s| s.parse),
            write: median_of(|s| s.write),
            peak: median_of(|s| s.peak),
        }
    });
    let [_, bundle_size, lines_size] = files.map(|f| fs::metadata(f).unwrap().len() as f64);

    // Each number must be at most its target.
    let results = [
        (
            "Patient, parse and write, ms",
            (patient.parse + patient.write) * 1e3,
            0.5,
        ),
        ("Bundle, parse, s", bundle.parse, 3.0),
        ("Bundle, write, s", bundle.write, 1.5),
        (
            "Bundle, peak memory / text",
            bundle.peak / bundle_size,
            10.0,
        ),
        (
            "NDJSON, parse, ms per MB",
            lines.parse * 1e3 / (lines_size / MB),
            50.0,
        ),
        (
            "NDJSON, write, ms per MB",
            lines.write * 1e3 / (lines_size / MB),
            25.0,
        ),
        ("NDJSON, peak memory, MB", lines.peak / MB, 10.0),
    ];
    let mut missed = false;
    for (name, result, target) in results {
        let verdict = match result {
            _ if result.is_nan() => "unknown: only Linux tells",
            _ if result <= target => "met",
            _ => "MISSED",
        };
        missed |= verdict == "MISSED";
        println!("{name:<30} {result:>7.3}  target {target:>4}  {verdict}");
    }
    ExitCode::from(u8::from(missed))
}

/// Measures this checkout and `base` in turns, so that a busy machine slows both.
fn compare(base: &Path) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let base = fs::canonicalize(base).unwrap();
    let mut slower = false;
    for file in prepare(root) {
        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
        for _ in 0..ROUNDS {
            theirs.push(sample(&base, &file));
            ours.push(sample(root, &file));
        }
        let case = file.file_stem().unwrap().display();
        let values = ["parse", "write", "peak memory"];
        for (i, name) in values.into_iter().enumerate() {
            // The least disturbed round.
            let best = |samples: &[Sample]| {
                samples
                    .iter()
                    .map(|s| [s.parse, s.write, s.peak][i])
                    .fold(f64::NAN, f64::min)
            };
            let change = (best(&ours) / best(&theirs) - 1.0) * 100.0;
            let verdict = match change {
                _ if change.is_nan() => "unknown: only Linux tells",
                _ if change > LIMIT => "SLOWER",
                _ => "ok",
            };
            slower |= verdict == "SLOWER";
            println!(
                "{:<20} {change:>+6.1}%  {verdict}",
                format!("{case} {name}")
            );
        }
    }
    ExitCode::from(u8::from(slower))
}

/// Writes one Patient, the largest Bundle, and the resources of 40 Bundles as lines.
fn prepare(root: &Path) -> [PathBuf; 3] {
    let synthea = fs::read_dir(root.join(SYNTHEA))
        .unwrap_or_else(|e| panic!("{SYNTHEA}: {e}. Run `dotnet run tests/examples.cs` first."));
    let mut bundles: Vec<_> = synthea.map(|f| f.unwrap().path()).collect();
    bundles.sort();
    let largest = bundles
        .iter()
        .max_by_key(|f| fs::metadata(f).unwrap().len());

    let mut lines = String::new();
    for file in bundles.iter().take(40) {
        let bundle = ironfly::parse(&fs::read_to_string(file).unwrap()).unwrap();
        for entry in bundle.all("entry") {
            lines += &entry.get("resource").unwrap().resource().unwrap().to_json();
            lines.push('\n');
        }
    }

    let folder = root.join("target/speed");
    fs::create_dir_all(&folder).unwrap();
    let files = ["patient.json", "bundle.json", "lines.ndjson"].map(|name| folder.join(name));
    // Each Bundle starts with its Patient.
    fs::write(&files[0], lines.lines().next().unwrap()).unwrap();
    fs::copy(largest.unwrap(), &files[1]).unwrap();
    fs::write(&files[2], &lines).unwrap();
    files
}

struct Sample {
    /// Seconds.
    parse: f64,
    write: f64,
    /// Bytes that parsing needed at most, without the text. NaN where the system doesn't tell.
    peak: f64,
}

/// Measures in a new process, so that no case is affected by the memory another one used.
fn sample(root: &Path, file: &Path) -> Sample {
    let output = Command::new("cargo")
        .args(["bench", "--quiet", "--bench", "speed", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .args(["--", "--measure"])
        .arg(file)
        .stderr(Stdio::inherit())
        .output()
        .unwrap();
    assert!(output.status.success(), "{} failed", root.display());
    let text = String::from_utf8(output.stdout).unwrap();
    let numbers: Vec<f64> = text
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    let [parse, write, peak] = numbers[..] else {
        panic!("not a sample: {text}");
    };
    Sample { parse, write, peak }
}

fn measure(file: &Path) -> Sample {
    let text = fs::read_to_string(file).unwrap();
    let texts: Vec<&str> = match file.extension().is_some_and(|e| e == "ndjson") {
        true => text.lines().collect(),
        false => vec![&text],
    };
    // The first parse loads the metadata.
    ironfly::parse(r#"{"resourceType":"Patient"}"#).unwrap();

    // Makes the peak start again from what is in use now: https://man7.org/linux/man-pages/man5/proc_pid_clear_refs.5.html
    let _ = fs::write("/proc/self/clear_refs", "5");
    let before = memory("VmRSS:");
    for text in &texts {
        hint::black_box(ironfly::parse(text).unwrap());
    }
    let peak = memory("VmHWM:") - before;

    let (mut parses, mut writes) = (Vec::new(), Vec::new());
    let start = Instant::now();
    while parses.is_empty() || start.elapsed() < Duration::from_millis(500) {
        let (parse, write) = round_trip(&texts);
        parses.push(parse.as_secs_f64());
        writes.push(write.as_secs_f64());
    }
    Sample {
        parse: median(parses),
        write: median(writes),
        peak,
    }
}

/// The time to parse and to write, each with freeing its result.
fn round_trip(texts: &[&str]) -> (Duration, Duration) {
    let (mut parse, mut write) = (Duration::ZERO, Duration::ZERO);
    for text in texts {
        let start = Instant::now();
        let resource = ironfly::parse(hint::black_box(text)).unwrap();
        parse += start.elapsed();

        let start = Instant::now();
        drop(hint::black_box(resource.to_json()));
        write += start.elapsed();

        let start = Instant::now();
        drop(resource);
        parse += start.elapsed();
    }
    (parse, write)
}

/// Bytes, from a line such as `VmRSS:     7796 kB`.
fn memory(name: &str) -> f64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix(name));
    let number = line.and_then(|l| l.trim().strip_suffix(" kB")?.parse::<f64>().ok());
    number.map_or(f64::NAN, |kb| kb * 1024.0)
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}
