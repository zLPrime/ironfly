# Validator

A separate crate, `ironfly-validator` in `poc/validator/`, reports what is wrong with a resource, like the [HL7 validator](https://github.com/hapifhir/org.hl7.fhir.core):

```json
{ "resourceType": "Patient", "active": true,
  "contact": [{ "gender": "female" }] }
```

```text
warning dom-6 Patient (line 1, column 1): A resource should have narrative for robust management
error pat-1 Patient.contact[0] (line 2, column 15): SHALL at least contain a contact's details or a reference to an organization
```

```rust
let issues = ironfly_validator::validate(json, &Answers::default()); // Vec<Issue>, never an Err
issues.iter().any(Issue::is_error)
ironfly_validator::outcome(&issues)                                  // An OperationOutcome, as JSON
```

It has no files, network or processes: the command line and the web page only call it.

| It reports | As |
|---|---|
| What `parse` finds | `error`, or `fatal` for JSON that can't be read. Then nothing else is checked, as there is no resource |
| What `validate` finds | `error` |
| A [rule](#rules) of R4 that doesn't hold | `error`, or `warning` where R4 says so, as for `dom-6` |
| A [reference](#followed-references) to something of a wrong type | `error` |
| Codes that nobody could check | `warning`, or without a [server](#terminology-server) one `information` for each code system |
| Rules it doesn't check | One `information` for each resource type, with their names |

Nothing is skipped in silence: a resource without any issue gets the `information` `All OK`.

**Lines and columns** count from 1, and tell where the value starts. A missing element is at the one that lacks it.

## Rules

R4 has 240 rules, called [invariants](https://hl7.org/fhir/R4/conformance-rules.html#constraints), such as `per-1`: a Period must not end before it starts.
`rules.txt` lists them all, generated from the official definitions like `r4.txt`. They are written in FHIRPath, which Ironfly doesn't have, so `types.rs` and `resources.rs` have 179 of them in Rust.

- **Checked:** those of data types, `DomainResource` and `Bundle`, of resources that hold data, such as `obs-6` of Observation, and of most that define something, such as Questionnaire and ValueSet.
- **Not checked:** those of StructureDefinition and ElementDefinition, TestScript and TestReport, and ImplementationGuide, and `ctm-1` of CareTeam. An issue `UNCHECKED_RULES` names them where they would apply.
- **Dates** of different precision are only wrong if every reading is: `2012-03` to `2012` is fine, `2012-03` to `2012-02` isn't. Without a zone on both, only the day counts.
- **Narrative** (`txt-1`, `txt-2`) is read as XML, and may only have the elements and attributes that [R4 allows](https://hl7.org/fhir/R4/narrative.html#xhtml). So `&nbsp;` is an error, as R4 has no HTML entities: `&#160;` is right.
- **A contained resource** needs no narrative, so `dom-6` leaves it out.
- **Checked against the HL7 validator:** [Tests](#tests) lists where it differs.

## Followed references

```json
"contained": [{ "resourceType": "Medication", "id": "m1" }], "subject": { "reference": "#m1" }
```

is `INVALID_REFERENCE Observation.subject`, which `validate` alone [can't tell](../../docs/spec.md#references).

- **`#m1`** leads to a contained resource. If there is none, that is `ref-1`.
- **`urn:uuid:…`**, or any other text that says no type, leads to the entry of the Bundle with that `fullUrl`. If there is none, nothing is reported: it may be elsewhere.
- **A `type`** that isn't the one it leads to is an error too.

## Command line

```sh
cargo run --release --bin validate -- -i patients -o outcomes
```

checks each `.json` file of a folder, or one file, and prints its issues. With `-o`, it also writes each outcome to that folder, under the same name. `-tx` comes last, and names a [terminology server](#terminology-server).

- **The exit code** is 1 if a file has an error, or couldn't be read or written. It is 2 if nothing could start.
- **No file is overwritten,** as in the [anonymizer](../anonymizer/README.md#command-line).

## Terminology server

```sh
cargo run --release --bin validate -- -i patients -o outcomes -tx https://tx.fhir.org/r4
```

also asks that server about the codes R4 doesn't list, as [`validate_with`](../../docs/spec.md#terminology) does:

```text
error INVALID_CODE ChargeItem.reason[0].coding[0] (line 94, column 9): Unknown code '123456' in the CodeSystem 'http://hl7.org/fhir/sid/icd-10' version '2019-covid-expanded'
```

- **What leaves the computer:** codes, the URLs and versions of their code systems, and the URLs of R4's value sets. That includes a hospital's own codes. No other part of a file, and no file name.
- **A code system it doesn't know** is the `warning` `UNCHECKED_CODE`.
- **Each question is asked once in a run,** in batches of 100, after reading all files.
- **If the server fails,** the program stops with exit code 2, before it prints an issue or writes a file. So does an answer that isn't valid R4, or has too few or too many results.
- **It runs the program `curl`,** with a limit of 2 minutes for each request, and without `~/.curlrc`. A proxy has to be in the environment, such as `https_proxy`.
- **The server needs `$batch-validate-code`,** and must name an unknown code system in `x-caused-by-unknown-system`, as tx.fhir.org does. Else its codes would be `INVALID_CODE`.

The library only writes the requests and reads the answers. Who uses it sends them:

```rust
let mut answers = Answers::default();
for request in requests(&answers.questions([json]))? {
    let response = post(&format!("{server}/{}", request.path), &request.body)?;
    answers.read(&request, &response)?;                       // Err: the server failed
}
validate(json, &answers)
```

## Web page

```sh
cargo run --release --bin validate-page   # then open http://127.0.0.1:8080
```

shows the resource at the left, with line numbers, and at the right Ironfly's issues above those of the HL7 validator, the worst first.

- **Lines with an issue** are marked: red for an error, amber for a warning, a gray bar for information. A click on an issue selects its line.
- **`only here`** marks an error or warning when the other list has nothing of the same rule at the same path, nor anything else there except another rule. Each heading counts them: `6 errors, 2 warnings · 1 only here`. Information isn't compared.
- **Ironfly checks after each change.** The other tool starts 0.8 s after the last one, and needs 10 to 30 s. It is stopped after 120 s.
- **The other tool** is the first of `poc/validator/tools.txt`. Another port, tools file and limit can follow: `-- 8081 my-tools.txt 60`.
- **No terminology server:** the page never sends anything to the Internet, so codes such as LOINC's are only counted.
- **Only for this computer,** and patient data is deleted after a run, as on the [anonymizer's page](../anonymizer/README.md#web-page), whose server it uses. But a run of the HL7 validator that is stopped after 120 s leaves a copy in the folder for temporary files, in `ironfly-…`.

## Tests

```text
hl7 | dotnet run poc/validator/hl7.cs -- {input} {output}
```

`poc/validator/tools.txt` has a line for each tool to compare the validator with. A new one needs only a line, if it writes an OperationOutcome for each file with the texts of the HL7 validator.
`dotnet run poc/validator/tests/compare.cs` takes about 4 minutes. Both must find the same rules of R4 broken at the same places, and the same references to a wrong type:

- **Our cases:** each line of `poc/validator/tests/cases.txt`, such as `pat-1 contact[1] | Patient "contact":[…]`.
- **The official examples,** except each StructureDefinition and files over 1 MB, which take two thirds of the time. `-- all` adds them, and takes 12 minutes.
- **HL7's test cases,** which record what its validator found. They don't record `dom-6`.
- **`not read`** marks a file that Ironfly can't parse, so there is nothing to compare. The suites for parsing settle those.

A settled difference says who alone reports what, such as `only hl7 per-1 | Patient "name":[…]`. The validator follows R4, or a rule's words where its FHIRPath can't work, as in `app-4`, which has `no-show` for the code `noshow`.

**The HL7 validator's odd ways,** so that nobody has to find them again:

- **A FHIRPath that gives nothing counts as broken,** such as `kind != 'instance'` without a `kind`, or `2012-03 <= 2012`.
- **Some rules have texts of their own,** without a name: `dom-3`, errors in a narrative, and references to a wrong type. `dom-3` is at the contained resource, not at the one around it.
- **It compares numbers without their units** in `rng-2`.
- **LOINC codes of vital signs,** such as `29463-7`, make it apply a profile too, so it reports more than R4's own rules.
- **Loading takes about 10 s,** and minutes on the very first run.
- **Each start asks `packages2.fhir.org` for the newest `hl7.terminology`,** even without a terminology server, and waits minutes if that is slow. So `hl7.cs` forbids it the network, except when a first run has to fetch the FHIR packages. It then keeps using those, until you delete `~/.fhir`.
- **It opens thousands of small files one by one,** and Windows scans each for viruses first. When it hasn't for a while, that takes minutes, so `hl7.cs` opens them beside it, 32 at once.

`cargo test` covers the rest offline.
