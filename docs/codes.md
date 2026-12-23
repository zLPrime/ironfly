# Codes

How `patient.gender()` could give `AdministrativeGender::Male` instead of the text `male`. A [proposal](plan.md#enums-for-codes): nothing here is built.

```text
"gender": "male"      today: Some("male")      with an enum: AdministrativeGender::Male
```

Three patients show the differences:

| Name | JSON | |
|---|---|---|
| `male` | `"gender": "male"` | In the value set |
| `m` | `"gender": "M"` | Outside it. `parse` accepts it, and `validate` reports it |
| `absent` | `"_gender": {"extension": [...]}` | No code, only an extension that says why |

The document compares seven solutions, and [recommends](#recommendation) the last.

## Solutions

An expression with a comment shows its value. Every example here was compiled and run against a prototype of its solution, over all of `r4.txt`.

### 1. Text

As now.

```rust
male.gender()?.text()               // Some("male")
m.gender()?.text()                  // Some("M")
absent.gender()?.text()             // None
male.gender()?.text()? == "mael"    // false: a typo compiles
Patient::new().gender("mael")       // Compiles
patient.gender().set("female").ok()?;
```

### 2. Constants

A name for each text. Classes don't change.

```rust
male.gender()?.text()? == AdministrativeGender::MALE    // true
let name = match m.gender()?.text().as_deref() {
    Some(AdministrativeGender::MALE) => "man",
    Some(AdministrativeGender::FEMALE) => "woman",
    _ => "?",                       // Nothing says that OTHER and UNKNOWN are missing
};
patient.gender().set(AdministrativeGender::FEMALE).ok()?;
Patient::new().gender(ObservationStatus::FINAL)    // Compiles
```

A typo in a name doesn't compile, but a constant of the wrong value set does.

### 3. Enums apart

Classes still give text. The caller turns it into an enum.

```rust
AdministrativeGender::from_code(&male.gender()?.text()?)    // Some(Male)
AdministrativeGender::from_code(&m.gender()?.text()?)       // None
ObservationStatus::from_code(&male.gender()?.text()?)       // None: the wrong enum compiles
patient.gender().set(AdministrativeGender::Female).ok()?;
Patient::new().gender(ObservationStatus::Final)             // Compiles
```

It works on the generic tree too, but nothing says which enum belongs to an element.

### 4. Wrapper

A type for each value set, which holds any text.

```rust
male.gender()?.value()                                   // Some(AdministrativeGender("male"))
m.gender()?.value()                                      // Some(AdministrativeGender("M"))
absent.gender()?.value()                                 // None
male.gender()?.value()? == AdministrativeGender::MALE    // true
let name = match m.gender()?.value()? {
    AdministrativeGender::MALE => "man",
    AdministrativeGender::FEMALE => "woman",
    _ => "?",                       // As with constants
};
patient.gender().set(AdministrativeGender::FEMALE).ok()?;
Patient::new().gender(AdministrativeGender("mael"))      // Compiles
```

```rust,compile_fail,E0308
male.gender()?.value()? == ObservationStatus::FINAL;
```

A `match` needs the text to be a `&str`. So a code outside the list that was written with JSON escapes has no `value()`, only `text()`.

### 5. Enum with other text

```rust
male.gender()?.value()      // Some(Male)
m.gender()?.value()         // Some(NotListed("M"))
absent.gender()?.value()    // None
let name = match m.gender()?.value()? {
    AdministrativeGender::Male => "man",
    AdministrativeGender::Female => "woman",
    AdministrativeGender::Other | AdministrativeGender::Unknown => "?",
    AdministrativeGender::NotListed(_) => "not in R4",
};
patient.gender().set(AdministrativeGender::Female).ok()?;
Patient::new().gender(AdministrativeGender::NotListed("mael".into()))      // Compiles
AdministrativeGender::NotListed("male".into()) == AdministrativeGender::Male    // false: two ways to write one code
```

The usual name, `Other(text)`, doesn't compile here: `other` is a code of this value set, and of six more.

```rust,compile_fail,E0428
enum AdministrativeGender<'a> { Male, Female, Other, Unknown, Other(Cow<'a, str>) }
```

The enum borrows the JSON text, so it isn't `Copy`, and to keep it longer you must copy that text.

### 6. Closed enum, `Option`

Only the codes of R4. Anything else is `None`, and `text()` has it.

```rust
male.gender()?.value()      // Some(Male)
m.gender()?.value()         // None
absent.gender()?.value()    // None
m.gender()?.text()          // Some("M")
patient.gender().set(AdministrativeGender::Female).ok()?;
```

`M` and no code look the same, so a count loses a patient without a word:

```rust
let patients = [male, m, absent];
let genders = patients.iter().filter_map(|p| p.gender()?.value());
genders.count()             // 1
```

To see the difference, ask for both:

```rust
let gender = m.gender()?;
let name = match (gender.value(), gender.text()) {
    (Some(gender), _) => gender.code().to_string(),
    (None, Some(text)) => format!("not in R4: {text}"),
    (None, None) => "absent".into(),
};
name                        // "not in R4: M"
```

### 7. Closed enum, `Result`

The same enum, but a code outside the list is an error that holds its text.

```rust
male.gender()?.value()      // Some(Ok(Male))
m.gender()?.value()         // Some(Err("M"))
absent.gender()?.value()    // None
m.gender()?.value()?.ok()   // None: as in 6, but the code says so
let name = match m.gender()?.value() {
    Some(Ok(AdministrativeGender::Male)) => "man",
    Some(Ok(AdministrativeGender::Female)) => "woman",
    Some(Ok(AdministrativeGender::Other | AdministrativeGender::Unknown)) => "?",
    Some(Err(_)) => "not in R4",
    None => "absent",
};
patient.gender().set(AdministrativeGender::Female).ok()?;
```

A `match` that forgets one doesn't compile. Nor does it in 5 and 6.

```rust,compile_fail,E0004
let name = match m.gender()?.value() {
    Some(Ok(AdministrativeGender::Male)) => "man",
    Some(Ok(AdministrativeGender::Female)) => "woman",
    None => "absent",
};
```

Nor does a code of another value set, in 4 to 7:

```rust,compile_fail,E0277
Patient::new().gender(ObservationStatus::Final);
```

It is one step longer for those who don't care why there is no code.

## Gaps

What each solution does with each gap:

| | 1. Text | 2. Constants | 3. Enums apart | 4. Wrapper | 5. Other text | 6. `Option` | 7. `Result` |
|---|---|---|---|---|---|---|---|
| **`"M"`, outside the list** | `"M"` | `"M"` | `None` | `("M")` | `NotListed("M")` | `None`; `text()` has it | `Err("M")` |
| **Only an extension** | `None` | `None` | No text to convert | `None` | `None` | `None`, like `"M"` | `None` |
| **`<=`, `4.0.1`** | As they are | [Names](#names) | Names | Names | Names | Names | Names |
| **Value sets that share a name** | No names | Their ids | Their ids | Their ids | Their ids | Their ids | Their ids |
| **[Long lists](#long-lists)**: `spdx-license` | Nothing to add | 346 constants | 346 variants | 346 constants | 346 variants, and one | 346 variants | 346 variants |
| **[Open lists](#open-lists)**: MIME types | Text | Text | Text | Text | Text | Text | Text |
| **[`CodeableConcept`](#codeableconcept)** | By hand | By hand, with names | `find`, `concept` | `find`; `concept` may be `None` | `find`; `concept` may be `None` | `find`, `concept` | `find`, `concept` |
| **[`.gender("male")`](#text-in-new-values)** | Works | Works | Works | Can work | Can work | Can work | Can work |

What the compiler catches:

| | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|
| A typo in a name | no | yes | yes | yes | yes | yes | yes |
| A code of another value set | no | no | no | yes | yes | yes | yes |
| A `match` that forgets a code of R4 | no | no | yes | no | yes | yes | yes |
| A `match` that forgets `"M"` | no | asks for `_` | no | asks for `_` | yes | no | yes |

### Names

```rust
quantity.comparator()?.value()    // Some(Ok(LessOrEqual))
Quantity::new().value("100").comparator(QuantityComparator::LessOrEqual)    // Compiles
FHIRVersion::V4_0_1.code()        // "4.0.1"
EventTiming::MORNEarly.code()     // "MORN.early"
AuditEventOutcome::MinorFailure.code()    // "4"
```

- **A rule names most codes:** each part starts with a capital, two numbers keep a `_` between them, and a number at the start gets a `V`. No two codes of a value set get the same name.
- **20 codes need a name by hand,** in five value sets: symbols, such as `<=`, and numbers that say nothing, such as `4`. R4 has a display for each, such as "Minor failure". The names belong in `r4.txt`, such as `4=MinorFailure`.
- **Value sets are named by their id,** such as `medication-status`. R4 calls two of them "Medication Status Codes", but their ids differ: `MedicationStatus` and `MedicationStatementStatus`. No id gives the name of a class.
- **Value sets with the same codes stay apart:** `FlagStatus::Active` isn't a `SubstanceStatus`, though both list `active`, `inactive` and `entered-in-error`.

### Long lists

```rust
SpdxLicense::Apache2_0.code()     // "Apache-2.0"
SpdxLicense::ALL.len()            // 346
```

Half of the value sets have at most 4 codes. Four have over 100, and 918 of all 2,065 codes: `spdx-license`, `all-types`, `defined-types` and `resource-types`.
They work like the short ones, and leaving them as text saves [little compile time](#compile-time).

### Open lists

```rust
let photo = Attachment::new().content_type("image/png");    // Text in every solution
```

R4 doesn't list MIME types, currencies, UCUM units or LOINC's `LL379-9`, so `r4.txt` names no value set for them, and they stay `Text`.
So do codes whose list isn't required, such as `Patient.maritalStatus`, and `Extension.valueCode`.

### `CodeableConcept`

Ten elements have a code with its system inside a `CodeableConcept`, such as `Condition.clinicalStatus`. Both must match.

```rust
// 1. Text
let is_active = condition.clinical_status()?.coding().any(|c| {
    c.system().and_then(|s| s.text()).as_deref() == Some("http://terminology.hl7.org/CodeSystem/condition-clinical")
        && c.code().and_then(|c| c.text()).as_deref() == Some("active")
});
is_active    // true
```

```rust
// 2. Constants
let is_active = condition.clinical_status()?.coding().any(|c| {
    c.system().and_then(|s| s.text()).as_deref() == Some(ConditionClinical::SYSTEM)
        && c.code().and_then(|c| c.text()).as_deref() == Some(ConditionClinical::ACTIVE)
});
is_active    // true
```

The others can find it in one step, and create it with its system:

```rust
// 7. Closed enum, `Result`. The same in 3 and 6.
ConditionClinical::find(&condition.clinical_status()?)    // Some(Active)
ConditionClinical::find(&going_on.clinical_status()?)     // None: `going-on` isn't in the value set
Condition::new().clinical_status(ConditionClinical::Active.concept())    // Compiles
```

```rust
// 5. Enum with other text. The same in 4.
ConditionClinical::find(&going_on.clinical_status()?)                // None
ConditionClinical::NotListed("going-on".into()).concept().is_none()    // true: nothing tells its system
```

- **The class stays `CodeableConcept`,** as it may hold other codings and a `text`. So `find` can't know that the element is a `clinicalStatus`: the wrong enum compiles.
- **`find` gives `None` for `going-on`** in every solution. The codings still have it.

### Text in new values

Solutions 4 to 7 can take both, or only their own type:

```rust
Patient::new().gender("male")                          // Compiles, if both
Patient::new().gender(AdministrativeGender::Male)      // Compiles
AdministrativeGender::from_code("mael")                // None: for text that comes from elsewhere
```

| | Both | Only the type |
|---|---|---|
| Code of today | Works | Three calls in `typed/tests` stop compiling, such as `.status("empty")` |
| `.gender("mael")` | Compiles, and `validate` reports it | Doesn't compile |
| Copying `"M"` from one resource to another | `.gender("M")` | Only in 4 and 5, or with the generic `set("gender", "M")` |
| Like the other classes | Yes: `.birth_date("yesterday")` compiles too | No |

## Compile time

A clean build of `ironfly-typed` in debug takes 12.0 s today, and 12.9 s with a closed enum for every value set.

| | Debug | Release | Rebuild in debug |
|---|---|---|---|
| 1. Text | 12.0 s (11.8 to 12.3) | 24.5 s (24.3 to 25.4) | 3.4 s (3.3 to 4.3) |
| 2. Constants | 13.1 s (12.3 to 13.4) | 25.2 s (24.9 to 25.6) | 3.6 s (3.3 to 4.5) |
| 3. Enums apart | 12.8 s (12.7 to 12.8) | 25.0 s (25.0 to 25.8) | 3.9 s (3.6 to 4.7) |
| 4. Wrapper | 14.2 s (14.0 to 14.6) | 26.0 s (25.8 to 27.2) | 4.0 s (3.8 to 4.1) |
| 5. Enum with other text | 14.7 s (14.3 to 14.8) | 26.4 s (26.1 to 27.0) | 4.0 s (3.8 to 4.9) |
| 6 and 7. Closed enum | 12.9 s (12.6 to 13.2) | 25.1 s (24.9 to 25.4) | 3.9 s (3.7 to 4.8) |

- **Numbers:** the median, then the fastest and slowest: of 5 clean builds, or of 15 rebuilds, which vary more. The solutions took turns.
- **Clean** means only this crate: `ironfly` and `serde_json` were built before. **Rebuild** is after a small change in `typed/src/edit.rs`.
- **6 and 7** have the same generated file, so only 7 was measured.
- **A program that uses the crate** isn't slower to rebuild: 0.5 to 0.6 s after a change in it, with every solution.
- **Without the four long lists,** a debug build took 12.6 s instead of 13.0 s, in 5 runs of their own. A release build took the same.
- **Machine:** a laptop with an i7-12700H (14 cores), 16 GB and an SSD, on mains power. Windows 11 with Defender on, Rust 1.100.1. An editor and a browser were open, but nothing else compiled.

The generated file grows from 63,000 lines to 72,000 with a closed enum, and to 78,000 with other text.

## API draft

For solution 7. With 6, only the result of `value()` differs.

```rust
let gender = male.gender()?;          // Code<AdministrativeGender>, where it was Text
gender.value()                        // Some(Ok(Male))
gender.text()                         // Some("male")
gender.extension().count()            // 0
gender.generic().type_name()          // "code"

let resource = Patient::new().gender(AdministrativeGender::Male).build().ok()?;
let times = Timing::new().repeat(TimingRepeat::new().day_of_week([DaysOfWeek::Mon, DaysOfWeek::Tue]));
let limit = Quantity::new().value("100").comparator(QuantityComparator::LessOrEqual);

patient.gender().set(AdministrativeGender::Female).ok()?;
patient.gender().remove().ok()?;
```

- **`Code<T>`** is an eighth primitive class, for each `code` with a value set in `r4.txt`: 335 elements. Other codes stay `Text`.
- **Code of today** that calls `text()`, `extension()` or `generic()` still compiles. Code that writes the type, such as `let gender: Text = ...`, doesn't.
- **A code written with JSON escapes** is read like any other: `"\u006dale"` is `Male`.

Each of the 220 enums has:

```rust
trait CodeList: Copy + 'static {
    const ALL: &'static [Self];                               // In R4's order
    fn code(self) -> &'static str;                            // "male"
    fn system(self) -> &'static str;                          // "http://hl7.org/fhir/administrative-gender"
    fn from_code(code: &str) -> Option<Self>;
    fn find(concept: &CodeableConcept) -> Option<Self>;       // The first coding with a system and code of the list
    fn concept(self) -> New<CodeableConcept<'static>>;        // With its system and code
}
```

R4 is final at 4.0.1, so no code is added later, and a `match` over all of them stays complete.

## Recommendation

**Solution 7: a closed enum whose `value()` is a `Result`, with setters that also take text.**

- **`"M"` can't get lost.** Only 5 and 7 tell it from no code and make a `match` handle it. In 6 it is `None`, like `absent`, and the count above loses a patient. In 4 it falls under `_`, with every code of R4 that the `match` forgot.
- **7 over 5:** 5 adds 2.7 s to a debug build instead of 0.9 s, has two ways to write `male`, and borrows the JSON text.
- **7 over 6:** the generated code is the same, byte for byte, so the time is too. One method differs, and `.ok()` turns 7 into 6. After `validate`, 6 is just as safe: `None` can only be an extension.
- **7 over 2 and 3:** those take as long to compile, but accept a code of the wrong value set.
- **Setters that take text too:** no code of today breaks, `"M"` can be copied, and dates work the same way. `validate` reports a typo.

**What it costs:** 0.9 s of a clean debug build, 0.6 s of a release build and 0.4 s of a rebuild. 20 names by hand in `r4.txt`. An eighth primitive class, whose `value()` isn't a plain `Option` like the others.

**What isn't known:** how often `"M"` occurs. None of the 265,124 codes in 2,907 official examples is outside its value set or has only an extension, but HL7 checks those. Speed when it runs wasn't measured.

**When not to build it:** if nobody matches on codes. Text costs nothing, and `validate` already reports `"M"`.

## To decide

1. Which solution, or none?
2. If one of 4 to 7: do setters take text too, or only the type?
