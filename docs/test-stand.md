# Test stand

## How a test works

Test files live in `tests/corpus/`. Each has one line in `cases.txt`:

```text
# file                  | expect                                                         | source     | checks
patient/two-names.json  | ok                                                             | R4 Patient | name order
invalid/two-values.json | MULTIPLE_CHOICES Observation.value[x]                          | R4 Formats | only one value[x]
invalid/two-errors.json | UNKNOWN_ELEMENT Patient.colour, INVALID_TYPE Patient.active    | Spec       | both reported
```

`cargo test` runs every case, offline:

- **`ok`:** parse, write, and compare with the input. Property order may differ; number text may not.
- **Errors:** the category and path of each, separated by `, `, in the order the parser reports them. The parser must report exactly these.
- **`todo` in front:** not built yet. The run fails if it passes, so old marks get removed.

Round-trip alone would pass a parser that only copies JSON. So our own valid files also have a `.tree` file with the expected tree, in the format shown in [spec.md](spec.md):

```text
Patient
  text: Narrative
    status: code = empty
  name: HumanName
    given: string = Peter
    given: string
      id: string = a1
```

- **Repeating elements** get one line per item.
- **Primitive metadata** goes under its element. Without a value, there is no `=`.
- **Strings** use JSON escapes, without the quotes.

The limits on size and values have their cases in `tests/limits.rs`, which generates the text: the files would be too large to commit.

## What to cover

| Area | Cases |
|---|---|
| Basics | Simplest Patient and Observation, every primitive, every complex type |
| Choices | Every alternative of each choice element |
| Arrays | One item, many items, order, empty |
| Decimals | `75`, `75.5`, `75.50`, `0.001`, `-1.0` |
| Primitive metadata | Value and metadata, metadata only, arrays with gaps |
| Extensions | Simple, complex, nested, several, modifier |
| Errors | Every category in the spec |
| Realistic | All official R4 Patient and Observation examples |

## Who decides what is right

1. **The R4 specification** has the final word.
2. **Firely** round-trips the same files. It checks our tests before our parser exists.
3. **The HL7 validator** confirms that valid files are valid FHIR. Only its errors count: its warnings are advice, or need a terminology server.

Firely (`dotnet run tests/firely.cs`) and the validator (`dotnet run tests/validator.cs`) run with pinned versions, on demand and in CI whenever the test files or these checks change. `global.json` keeps them on .NET 10: on .NET 11, Firely accepts `24:00`. If they disagree with us, check the specification.

- **Firely** must reject each error file. Where it or we find errors in several places, it must find the same places.
- **The validator** must report each error of a file with several, at its path or, for an unknown property, at its parent.
  It reports more, because it also validates.

Never change an expected result just to make tools agree.

`dotnet run tests/examples.cs` round-trips every official R4 JSON example, and the 557 Bundles of Synthea's R4 sample data, through Ironfly and Firely.
Like the validator, they are pinned and hashed, and not committed. CI runs it whenever the code or the checks change.
Firely's errors for missing required elements are ignored, except for an extension's `url`: the rest is validation.
For each file both read, it also compares the code, value, unit, effective date and subject of every Observation in it, nested ones too.

## Fuzzing

A fuzzer mutates the test files into new texts, and keeps those that reach new code.
`fuzz/fuzz_targets/round_trip.rs` checks for each text that:

- `parse` never panics, and takes at most 10 seconds.
- A text that parses is written as the same JSON, which parses to the same tree.
- Reading its values never panics.

CI does this for half an hour every night.

To run it here, install it once:

```sh
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz
```

Then start it from the repository's folder. It runs for an hour, and Ctrl+C stops it sooner:

```sh
mkdir -p fuzz/corpus/round_trip
cargo +nightly fuzz run round_trip fuzz/corpus/round_trip tests/corpus -- -timeout=10 -max_total_time=3600
```

On Windows, use PowerShell. It also needs the C++ AddressSanitizer of Visual Studio, whose folder must be on the `PATH`:

```powershell
$asan = Get-ChildItem "C:\Program Files\Microsoft Visual Studio\*\*\VC\Tools\MSVC\*\bin\Hostx64\x64\clang_rt.asan_dynamic-x86_64.dll" | Select-Object -Last 1
$env:PATH = "$($asan.DirectoryName);$env:PATH"
mkdir -Force fuzz/corpus/round_trip | Out-Null
cargo +nightly fuzz run round_trip fuzz/corpus/round_trip tests/corpus -- -timeout=10 -max_total_time=3600
```

- **More at once:** start it again in another terminal. They share their inputs. `--jobs 4` does it in one, but then Ctrl+C doesn't stop it on Windows.
- **Progress:** `#43148 REDUCE cov: 3022 ...` means 43,148 texts tried. It ends with `Done 43148 runs` if it found nothing.
- **Inputs:** `fuzz/corpus/round_trip` keeps each text that reached new code. The next run goes on from them.
- **Findings:** the run stops at the first, and saves its text in `fuzz/artifacts/round_trip`. Make it a case first, then fix it.
  `cargo +nightly fuzz run round_trip fuzz/artifacts/round_trip/crash-...` tries it again.
