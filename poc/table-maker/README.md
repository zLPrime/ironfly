# Table maker

A separate crate, `ironfly-table-maker` in `poc/table-maker/`, turns FHIR R4 resources into rows, as a [SQL on FHIR](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html) view describes:

```json
{
  "resource": "Patient",
  "where": [{ "path": "active" }],
  "select": [
    { "column": [{ "name": "id", "path": "getResourceKey()" }, { "name": "born", "path": "birthDate", "type": "date" }] },
    { "forEach": "name", "column": [{ "name": "family", "path": "family" }] }
  ]
}
```

```text
id,born,family
23,1974-12-25,Chalmers
23,1974-12-25,Windsor
```

```rust
let mut view = View::new(view_json)?;   // Err: what it can't follow, before any resource is read
view.csv_header()                       // id,born,family
let rows = view.rows(patient_json)?;    // None for a resource of another type, or one that `where` leaves out
rows.csv()                              // 23,1974-12-25,Chalmers and the next line
rows.ndjson()                           // {"id":"23","born":"1974-12-25","family":"Chalmers"} and the next line
```

Both errors are text. The library has no files, network or processes: the command line only calls it.
The paths are [FHIRPaths](../../docs/spec.md#fhirpath) of `ironfly-fhirpath`.

To try a view, open the [website](../web/README.md): it shows the table beside that of the reference implementation.

- **Columns** come in the order of the view: of each `select` its own, then those of the selects in it, then those of its `unionAll`.
- **A Bundle** is only what holds the resources, so each `entry.resource` counts as if it were given alone, but [only one level deep](https://build.fhir.org/ig/HL7/sql-on-fhir/en/OperationDefinition-SQLRun.html): what is in a Bundle inside it gets no rows. For a view of `Bundle`, it is the resource.
- **`contained` resources** get no rows of their own, as the [specification](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#contained-resources) says. A path can go into them.
- **`forEachOrNull` that finds nothing** gives one row, in which every column of that select is null, also those inside it. Only a column whose path is `%rowIndex` is 0.
- **`repeat`** goes into each item before the next one: `1`, `1.1`, `1.2`, `2`. `%rowIndex` counts all of them.

**What it can't follow is an error,** never ignored. From `View::new`:

| In the view | Why |
|---|---|
| `"foreach": "name"`, `implicitRules`, `modifierExtension` | It doesn't know them, and they could change the rows. What only describes the view, such as `title`, is skipped, and so is a column's `tag` |
| `"fhirVersion": ["5.0.0"]` | Not for R4. Without a `fhirVersion`, it is taken as R4 |
| `"resource": "Pateint"`, `"path": "name.nmae"` | R4 has neither |
| Two columns named `id`, or a name such as `first name` | [Not allowed](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html) |
| `forEach` and `repeat` in one select | Only one of them can say what a row is. A select inside the other can have the second |
| Parts of a `unionAll` with other columns | They need the same names and types in the same order. A type has to be in all of them, or in none |
| `"type": "HumanName"` | A column holds only primitive values |
| `"valueDate": "yesterday"`, `valueInteger64` | R4 allows no such value, or has no such type |
| Two constants of one name, or one named `rowIndex` | It isn't clear which one counts |

And from `rows`, with the path or the column:

| In a resource | Why |
|---|---|
| What isn't valid R4 | As `parse` reports it |
| `name.given` finds two | Only a column with `"collection": true` takes several |
| `name` finds a HumanName | It isn't one value |
| `"type": "integer"`, but the path finds text | Of a type, only what counts is how JSON writes it: a text, a boolean, an integer or a decimal. So a `date` can be in a column of `dateTime`, and an integer in one of `decimal` |
| `multipleBirth` finds `true`, but `2` in an earlier row | [All values of a column](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#column-types) have one type |
| `where` finds something else than one boolean | Nothing found only leaves the resource out |
| `repeat` with `$this` | It would never end |

**A column without a `type`** gets that of its first value. This is FHIR's type, so an `id` and a `code` are two, also in the parts of a `unionAll`.
Constants and computed values only have FHIRPath's: a `valueCode` gives a `string`, and `lowBoundary()` of an `instant` a `dateTime`, though the specification wants an `instant`.

Which resource has the error depends on their order. To avoid it, declare the type: `string` takes an `id` and a `code`, and `decimal` an integer too. If none fits, make a column of each:

```json
{ "name": "birth_number", "path": "multipleBirth.ofType(integer)" }, { "name": "is_multiple", "path": "multipleBirth.ofType(boolean)" }
```

A `View` remembers these types from one resource to the next, so each table needs a new one.

**With `"collection": true`, the value is always a list,** also `[]` and `["Peter"]`. The specification's [algorithm](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#processing-algorithm) gives null and `"Peter"` there, but its tests want the list.

## Keys

```text
Patient "id": "23"                      getResourceKey()          ->   23
Observation.subject "Patient/23"        subject.getReferenceKey() ->   23
```

They are SQL on FHIR's own functions, to join tables with each other. The key is the `id`.

| Reference | Key |
|---|---|
| `Patient/23`, `Patient/23/_history/2`, `http://x.org/fhir/Patient/23` | `23` |
| The `fullUrl` of another entry in the Bundle, such as `urn:uuid:c757…` | The `id` of its resource |
| `Patient/23` with `getReferenceKey(Observation)`, or even `getReferenceKey(Quantity)` | Nothing, as it is of another type |
| A `fullUrl` that two different resources have | Nothing, as it could be either |
| Any other, such as `#p1`, `urn:uuid:c757…` alone, or only a `display` | Nothing, as the [specification](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html) demands for what isn't supported |

- **Two types can have the same id:** `Patient/1` and `Group/1` both give `1`. So for a reference to several types, use `getReferenceKey(Patient)`.
- **The server isn't compared:** `http://x.org/fhir/Patient/23` and `http://y.org/fhir/Patient/23` give the same key.

## Values

| Value | CSV | NDJSON |
|---|---|---|
| The decimal `75.50` | `75.50` | `75.50` |
| `Smith, "Bob"` | `"Smith, ""Bob"""` | `"Smith, \"Bob\""` |
| None, or one with only an extension | Empty, but `""` if the table has only this column, as many programs skip an empty line | `null` |
| The text `''` | `""` | `""` |
| Two `given` in a collection | `"[""Peter"",""James""]"` | `["Peter","James"]` |

A date is text, as precise as in the resource.

## Command line

```sh
cargo run --release --bin tabulate -- -i patients -o names.csv -v names.json
```

makes one table of all resources in a folder, or in one file. The table is CSV, or NDJSON if its name ends in `.ndjson`. The options come in this order.

- **Each `.json` file** has one resource, such as a Bundle. An `.ndjson` file has one on each line, as servers export them. Other files in the folder are left out, and named.
- **An error in one resource** doesn't stop the others. It gets no rows, not even those of its Bundle without the error, and the exit code is 1. It is 2 if nothing could start, such as with a wrong view or without any such file, or if the table can't be written.
- **No file is overwritten:** if the table exists, that is an error.

## Tests

`dotnet run tests/sql-on-fhir.cs` downloads [SQL on FHIR's tests](https://github.com/FHIR/sql-on-fhir.js/tree/main/tests), pinned and hashed, and runs them with `poc/table-maker/tests/sql_on_fhir.rs`. All 144 are for R4 and have to pass. A column is compared by its name, and rows in any order, as they [aren't part](https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#processing-algorithm) of the result.

### Compared with the reference implementation

```text
sof-js | docker build … poc/table-maker/sof-js | docker run … ironfly-sof-js
```

`poc/table-maker/tools.txt` has a line for each tool to compare the table maker with: its name, what prepares it, and its command. The command answers each line with a line, so any tool needs only a small wrapper such as [rows.js](sof-js/rows.js):

```text
{"view":{…},"resources":[{…}]}   ->   {"rows":[{"id":"23"}]} or {"error":"…"}
```

The website asks it too, through [serve.js](sof-js/serve.js).

`dotnet run poc/table-maker/tests/compare.cs` runs each. It needs Docker, and prints what passes, what differs and how long it took:

- **SQL on FHIR's tests:** the result must be the expected rows, the expected columns if the test has them, or an error where it expects one.
- **Our cases,** those of `cases.txt` below, except its CSV.
- **The official examples:** three views, of patients, observations and questionnaires. All must give the same rows. This is also what is timed, without the start of the other tools.

Rows count in any order, and numbers by their value, as JavaScript reads `75.50` as `75.5`.

It also prints what the [published test reports](https://github.com/FHIR/sql-on-fhir.js/blob/main/test_report/public/implementations.json) of other implementations say about these tests, and writes ours in the same format to `target/table-maker/test_report.json`. We publish it nowhere.
`poc/table-maker/reports.txt` pins each report. Four have no version in their address. If one changes, it isn't read until its hash is updated, and nothing fails.

**The reference implementation** has odd ways, listed so that nobody has to read its source:

- **It checks little of a view:** not two columns of one name, `forEach` beside `repeat`, names, unknown elements such as `name.nmae`, declared types, or two types in one column. But it refuses elements that a view can have, such as `fhirVersion` and `profile`.
- **It lacks `lowBoundary()` and `highBoundary()`.**
- **Its columns are in another order:** those of a later select come before those of an earlier one, and nested ones before those around them.
- **`forEachOrNull` that finds nothing** still looks into the selects inside, so a `forEach` there leaves no row at all.
- **`getReferenceKey()` gives the last part of any text,** such as `#p1`, or `5` for `Patient?identifier=http://example.org/Patient/5`, and fails if there is only a `display`.
- **A column can hold a whole HumanName,** without declaring it.
- **Decimals lose digits** beyond the 16 or so of JavaScript, and `75.50` becomes `75.5`.
- **It doesn't take Bundles apart.** Only its server does, so `rows.js` does too.
- **Its own test runner proves less than it seems:** it runs the tests that expect an error without their resources, and never checks `expectColumns`.

### Offline

`cargo test` covers the rest. `poc/table-maker/tests/cases.txt` is a table of views, resources and rows:

```text
view   Patient id; {"forEach":"name","column":[{"name":"family","path":"family"}]}
in     Patient "id":"23","name":[{"family":"Chalmers"}]
row    {"id":"23","family":"Chalmers"}
```
