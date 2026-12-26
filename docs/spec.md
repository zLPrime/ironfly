# Spec

Ironfly is a Rust library that reads FHIR R4 (4.0.1) JSON into a generic resource tree, creates and edits such trees, and writes them back without losing anything.

```json
{
  "resourceType": "Observation",
  "status": "final",
  "valueQuantity": { "value": 75.50, "unit": "kg" }
}
```

becomes

```text
Observation
  status: code = final
  value[x]: Quantity
    value: decimal = 75.50
    unit: string = kg
```

## Parts

| Part | Job |
|---|---|
| Metadata (`meta/r4.txt`) | Lists each type's elements, their types and how many are allowed |
| Model | Holds any resource as a tree; no struct per resource; code can read every value |
| Parser | Turns JSON into the tree, guided by metadata |
| Writer | Turns the tree into JSON, guided by the same metadata |
| [Typed classes](#typed-classes) | Optional: a class for each type, over the same tree |

`r4.txt` is generated from the official R4 definitions, so no resource needs Rust code:

```text
Patient
  name          0..*  HumanName
  birthDate     0..1  date
  deceased[x]   0..1  boolean dateTime
```

It also has what a reference may point to, and the codes of a required binding, listed once under their value set's name:

```text
Observation
  status   1..1  code(observation-status)
  subject  0..1  Reference(Patient|Group|Device|Location)

(observation-status)
  http://hl7.org/fhir/observation-status  registered preliminary final amended corrected cancelled entered-in-error unknown
```

A value set whose codes R4 doesn't list has its URL instead, and the code system that R4 names:

```text
(mimetypes)  http://hl7.org/fhir/ValueSet/mimetypes
  urn:ietf:bcp:13
```

`code(mimetypes|xml|json|ttl)` allows three more codes. R4 says so in the comment of [`CapabilityStatement.format`](https://hl7.org/fhir/R4/capabilitystatement-definitions.html#CapabilityStatement.format) and `Signature.targetFormat`.

## Scope

- **Resources:** every R4 resource, alone or nested, as in `contained` or `Bundle.entry.resource`.
- **Primitives:** every R4 primitive. `xhtml` is checked only as a string: its XHTML rules are invariants, which are validation.
- **Complex types:** every R4 data type.

| Element in the JSON | What happens |
|---|---|
| In R4 | Parsed |
| Not in R4 | `UNKNOWN_ELEMENT` |
| A nested resource | Parsed as the type its own `resourceType` names |

**Out of scope:** XML, REST, following references.
**Later** ([plan](plan.md#later)): FHIRPath, profile validation, patch.

## Behaviour

- **Decimals** keep their exact text: `75.50` never becomes `75.5`.
- **Primitives** must match their FHIR format.
- **Primitive metadata:** `birthDate` and `_birthDate` form one element. In arrays, `given` and `_given` line up by position, with `null` filling gaps. `null` is an error anywhere else.
- **Choices:** `value[x]` takes one alternative and remembers its type.
- **Repeating elements** are always non-empty arrays and keep their order.
- **Extensions** need a `url`, kept exactly, plus either a value or nested extensions.
  The `url` is absolute, such as `http://example.org/x`, and not a URN. Only a part of a complex extension may have a relative one, such as `code`.
- **Missing required elements** are accepted, except `Extension.url`. [`validate`](#validating) reports the rest.

## Reading

```rust
let quantity = observation.get("valueQuantity")?;  // Or get("value[x]"), whichever type it took
quantity.get("value")?.text()      // Some("75.50"): the exact text
quantity.get("value")?.as_f64()    // Some(75.5)
patient.extension("http://hl7.org/fhir/us/core/StructureDefinition/us-core-race")?
```

Code reads a parsed resource without copying it. A missing element, or a value of another type, gives `None`: nothing is converted or guessed.

```rust
impl Resource {
    fn resource_type(&self) -> &str;                                   // Patient
    fn get(&self, name: &str) -> Option<&Element>;                     // The first item: name, value[x] or valueQuantity
    fn all(&self, name: &str) -> impl Iterator<Item = &Element>;       // Every item, in order
    fn extension(&self, url: &str) -> Option<&Element>;                // The first extension with exactly this url
    fn extensions(&self, url: &str) -> impl Iterator<Item = &Element>; // Every one, in order
    fn children(&self) -> impl Iterator<Item = &Element>;              // Every element, in order
}

impl Element {
    // The same get, all, extension, extensions and children.
    // A primitive's children are its metadata: id and extension, from _birthDate.
    fn name(&self) -> &str;                       // As defined: given, value[x]
    fn type_name(&self) -> &str;                  // decimal, Quantity; for a choice, the type it took
    fn text(&self) -> Option<Cow<str>>;           // A primitive's value: 75.50, true, 1974-12, an unescaped string
    fn as_bool(&self) -> Option<bool>;            // boolean
    fn as_i32(&self) -> Option<i32>;              // integer, positiveInt, unsignedInt
    fn as_f64(&self) -> Option<f64>;              // decimal and the integer types
    fn as_date_time(&self) -> Option<DateTime>;   // date, dateTime, instant
    fn as_time(&self) -> Option<Time>;            // time
    fn resource(&self) -> Option<&Resource>;      // A nested resource, as in contained or Bundle.entry.resource
}

/// As precise as its text: 1974-12 has no day.
pub struct DateTime<'a> { year: u16, month: Option<u8>, day: Option<u8>, time: Option<Time<'a>> }

/// 09:30:10.250+01:00 has the fraction "250" and the offset Some(60), in minutes. A time alone has no offset.
pub struct Time<'a> { hour: u8, minute: u8, second: u8, fraction: &'a str, offset: Option<i16> }
```

- An item with only metadata, such as a `null` in `given` filled by `_given`, has no `text()`.
- A date written with JSON escapes, such as `"\u0032015"`, has no `as_date_time()` or `as_time()`, as `Time` borrows its fraction from the JSON text. Its `text()` is right.
- Names are R4's, not resource-specific helpers: a gateway finds the patient with `get("subject")` or `get("patient")` itself.

## Creating and editing

```rust
let mut patient = Resource::new("Patient")?;
patient.set("birthDate", "1974-12-25")?;
patient.add("name", Object::new().with("family", "Chalmers").with("given", ["Peter", "James"]))?;
patient.set("name[0].given[1]", "Jim")?;               // Replaces James
patient.set("meta.lastUpdated", "2026-12-22T09:30:10Z")?; // Creates meta
patient.remove("name[0].given[0]")?;

patient.set("birthDate", "yesterday")  // Err: Patient.birthDate INVALID_PRIMITIVE. It is still 1974-12-25
```

Each edit makes the checks `parse` makes, and works in full or changes nothing. So a resource is as valid after an edit as after `parse`.

```rust
impl Resource { // Also Clone, to keep the original
    fn new(type_name: &str) -> Result<Resource, Vec<Error>>;                          // Without elements
    fn from_object(type_name: &str, object: Object) -> Result<Resource, Vec<Error>>;  // With these, or every error in them
    fn set(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>>; // Creates or replaces
    fn add(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>>; // One more item of a repeating element
    fn remove(&mut self, path: &str) -> Result<bool, Vec<Error>>;                     // false if it wasn't there
}

/// The elements of a complex value, such as a HumanName.
impl Object {
    fn new() -> Object;
    fn with(self, name: &str, value: impl Into<Input>) -> Object;
}

/// From &str, String, bool, i32, Object, Resource, and a Vec or array of one of them.
pub struct Input { .. }
```

**Paths** are those of errors, without the type: `name[0].given[1]`, or `entry[3].resource.birthDate` inside a nested resource.

- A missing parent is created if it doesn't repeat, such as `meta`. An item must exist: `name[0].family` on a Patient without names is `INVALID_PATH`.
- A repeating element without an index means all its items: `set` takes an array, and `remove` removes them all.
- `add` on an element that doesn't repeat, such as `birthDate`, is `INVALID_PATH`.
- A new choice needs its type, such as `valueQuantity`. `value[x]` finds the one that is there.
- A path into a choice of another type, such as `valuePeriod.start` where there is a `valueQuantity`, is `MULTIPLE_CHOICES`.

**Values**

- Text works for every primitive, just as `text()` returns it: `"75.50"` for a decimal, `"true"` for a boolean. `bool` and `i32` work only for their own types, and `i32` for a decimal.
  There is no `f64`: it would turn `75.50` into `75.5`.
- The same name twice in an `Object` is `DUPLICATE_KEY`, as in JSON.
- An `Object` for a primitive is its metadata, as `children()` reads it. There is no `_birthDate` and no `null`:

```rust
patient.add("birthDate.extension", Object::new()
    .with("url", "http://hl7.org/fhir/StructureDefinition/patient-birthTime")
    .with("valueDateTime", "1974-12-25T14:35:45-05:00"))?;
```

**What an edit replaces**

- `set` on a primitive replaces its value and keeps its metadata, or the reverse for an `Object`.
- `set` on anything else replaces all of it: a complex element, every item of an array, or a choice of another type, such as `valueString` over `valueQuantity`.
- Removing the last element inside another is `EMPTY_ELEMENT`: remove the outer one instead. A resource may be empty, and a primitive with a value needs no metadata.
- Removing an extension's `url` or only value is `INVALID_EXTENSION`.

**Limits:** nesting over 100 levels is `TOO_LARGE`. Size and the number of values aren't checked, as each edit would have to count the whole resource. So `parse` may refuse the JSON of a resource grown past them.

There is no `get_mut`: two elements reached that way could be swapped, such as a `status` with a `gender`, without any check.

## Validating

```rust
let observation = parse(r#"{"resourceType":"Observation","status":"final"}"#)?; // Parses
observation.validate()  // Err: Observation.code MISSING_ELEMENT
```

`validate` checks a parsed, new or edited resource, and those nested in it, against the official R4 definitions. It changes nothing.

```rust
impl Resource {
    fn validate(&self) -> Result<(), Vec<Error>>; // Every error at once
}
```

- **Required elements** are those with a minimum of 1 in `r4.txt`, such as `code  1..1  CodeableConcept`. A missing one is `MISSING_ELEMENT`, at the path it would have.
- **Only where its parent is:** a Patient without `link` is fine, but each `link` needs an `other`.
- **Metadata counts:** a `status` with only an extension, such as one that says why it is absent, isn't missing.
- **A choice** is one element: `MedicationRequest.medication[x]`.
- **Order:** the elements an object misses, in the order of `r4.txt`, then what is wrong inside it, in the order of the JSON.

### References

```json
"subject": { "reference": "Medication/1" }
```

is `INVALID_REFERENCE Observation.subject`: only a Patient, Group, Device or Location is allowed. Either part can tell the type:

| Reference | Type |
|---|---|
| `"reference": "Medication/1"`, also with `/_history/2` | Medication |
| `"reference": "https://example.org/fhir/Medication/1"` | Medication |
| `"reference": "Medication?identifier=123"`, as in a transaction | Medication |
| `"type": "Medication"` | Medication |
| `"reference": "#m1"`, `"urn:uuid:…"` or `"http://example.org/x"` | Unknown, so only `type` is checked |
| Only an `identifier` or `display` | Unknown |

- **Both must agree:** `"reference": "Patient/1", "type": "Group"` is an error too, even where any type is allowed.
- **`type` is a name:** R4 allows a URL, such as `http://hl7.org/fhir/StructureDefinition/Patient`, only in logical models.
- **Nothing is followed,** not even to a contained resource or another entry of the Bundle. So `#m1` may be of a wrong type without an error.

### Codes

`"gender": "M"` is `INVALID_CODE Patient.gender`, as its binding to `administrative-gender` is required. Upper and lower case differ.

- **A `code` with only an extension** has no code to check, so it is fine.
- **A `CodeableConcept`,** such as `Condition.clinicalStatus`, needs a `coding` with a `system` and `code` of the value set. Others may stand beside it, but only a `text` or an extension isn't enough.
- **Abstract codes** only group others, so they are left out: `question` as a `Questionnaire.item.type`.
- **Only [`validate_with`](#terminology) checks,** as R4 doesn't list their codes: MIME types, currencies, UCUM units, and LOINC's `LL379-9` for `MolecularSequence.structureVariant.variantType`.
- **Not checked either:** bindings that aren't required, such as that of `Patient.maritalStatus`.

### Terminology

```json
"code": { "coding": [{ "system": "http://loinc.org", "code": "29463-8" }] }
```

LOINC has `29463-7`, but no `29463-8`. R4 doesn't list LOINC's codes, so `validate` can't know. `validate_with` also asks a function you write:

```rust
observation.validate()                    // Ok
observation.validate_with(|question| {    // Err: Observation.code.coding[0] INVALID_CODE
    ask_my_server(question)
})
```

Ironfly never calls a network itself. The function can ask tx.fhir.org, Ontoserver or a local table.

```rust
impl Resource {
    fn validate_with(&self, check: impl FnMut(&Question) -> Answer) -> Result<(), Vec<Error>>; // Also all that validate reports
}

/// Is this code in this code system, or in this value set?
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Question {
    pub value_set: Option<String>,    // http://hl7.org/fhir/ValueSet/mimetypes
    pub system: String,               // http://loinc.org
    pub version: Option<String>,      // 2.62, from Coding.version
    pub code: String,                 // 29463-8
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Valid,
    Invalid(String),                  // Why, for the error's message
    Unknown,                          // The server doesn't know the system. Not for one that failed
}
```

The fields are the parameters of a server's [`ValueSet/$validate-code`](https://hl7.org/fhir/R4/valueset-operation-validate-code.html), or without a value set, of [`CodeSystem/$validate-code`](https://hl7.org/fhir/R4/codesystem-operation-validate-code.html).

**What it asks**

| In the JSON | Question |
|---|---|
| A `Coding` anywhere, with a `system` and `code` | Is the code in the system? Not about a code R4 lists for that system, whatever the `version`: `active` of `condition-clinical` |
| A `Quantity` with a `system` and `code`, such as `[lb_av]` of UCUM | The same |
| A `code` whose required value set R4 doesn't list: `"contentType": "png"` | Is it in `mimetypes`? The `system` is the one the value set names, `urn:ietf:bcp:13`. Not about a code R4 allows beside it, such as `json` as a `CapabilityStatement.format` |
| A `CodeableConcept` with such a value set: `variantType`, and three units | For each `coding`: is it in the value set? One must be |

**What it reports**

- **`Invalid`** is `INVALID_CODE`.
- **`Unknown`** is `UNCHECKED_CODE`, so `Ok` means that every code asked about is right. Real files have codes no server knows, such as a hospital's own. To accept those, skip that category.
- **A `CodeableConcept` outside its value set** is one error, `INVALID_CODE`. Its codings aren't reported too.

**When the server fails**

`Unknown` is only for a code system the server doesn't know. If it also meant a failure, who skips `UNCHECKED_CODE` would accept every code while the server is down. So keep the failure, and look at it first:

```rust
let mut failure = None;
let result = observation.validate_with(|question| {
    ask_my_server(question).unwrap_or_else(|error| { failure = Some(error); Answer::Unknown })
});
if let Some(error) = failure { return Err(error); } // `result` means nothing then.
```

**Many codes at once**

The function is called for each code, also for one it has seen. Synthea's 557 Bundles have 2,487,311 questions, but only 1,230 different ones; the Bundle with the most has 107,486, and 335 different ones. So collect them first, ask in one batch, async if you like, then validate:

```rust
let mut questions = HashSet::new();
let _ = bundle.validate_with(|q| { questions.insert(q.clone()); Answer::Unknown });
let answers: HashMap<Question, Answer> = ask_my_server_all(questions).await?;
bundle.validate_with(|q| answers.get(q).cloned().unwrap_or(Answer::Unknown))
```

This works because the questions never depend on the answers.

**Not checked**

- **A `Coding` without a `system`:** nothing says what its code means.
- **`display`:** a wrong one doesn't change what the code means.
- **Bindings that aren't required:** whether an [extensible](https://hl7.org/fhir/R4/terminologies.html#extensible) value set has a code that fits better is for people to judge. Its codings are still asked about.
- **The upper limit of a binding that isn't required,** such as any BCP 47 language for `Patient.communication.language`. R4 [does require it](https://hl7.org/fhir/R4/extension-elementdefinition-maxvalueset.html), so it is a gap, left for profile validation.

## Typed classes

A separate, optional crate, `ironfly-typed` in `typed/`, with a class for each R4 type. The compiler checks names, and which values fit.

```rust
let patient = Patient::read(&resource)?;               // None if it is another type
patient.birth_date()?.text()                           // Some("1974-12-25")
patient.birth_date()?.value()?.year                    // 1974
patient.active()?.value()                              // Some(true)
for name in patient.name() { name.family()?.text(); }
match observation.value()? {
    ObservationValue::Quantity(quantity) => quantity.value()?.text(), // Some("75.50")
    ObservationValue::String(text) => text.text(),
    _ => None,
}

let mut resource = Patient::new()                      // Every error at once
    .birth_date("1974-12-25")
    .name([HumanName::new().family("Chalmers").given(["Peter", "James"])])
    .build()?;

let mut patient = Patient::edit(&mut resource)?;       // None if it is another type
patient.name().at(0).given().at(1).set("Jim")?;
patient.name().add(HumanName::new().text("Pete"))?;
patient.active().remove()?;

patient.birth_dat()                                    // Doesn't compile, nor do the next three
patient.birth_date()?.as_bool()
patient.active().set("yes")
patient.birth_date().add("1974")                       // It doesn't repeat
```

A class holds no data: `Patient` points at a `Resource`, and `HumanName` or `Date` at an `Element`. So both ways work on the same resource, with the same checks.

```rust
impl<'a> Patient<'a> {                                  // Generated, as is each method named after an element
    fn read(resource: &'a Resource) -> Option<Patient<'a>>;
    fn generic(&self) -> &'a Resource;                  // For extension(url), or walking every element
    fn birth_date(&self) -> Option<Date<'a>>;
    fn name(&self) -> impl Iterator<Item = HumanName<'a>>;
    fn deceased(&self) -> Option<PatientDeceased<'a>>;  // A choice: Boolean(Boolean) or DateTime(Date)
    fn new() -> New<Patient>;
    fn edit(resource: impl Into<Edit<Resource>>) -> Option<Edit<Patient>>; // From &mut Resource, or a nested one
}

/// A new value: one method for each element, and for each type of a choice, such as `deceased_boolean`.
impl New<Patient> {
    fn birth_date(self, value: impl ValueOf<Date>) -> Self;
    fn build(self) -> Result<Resource, Vec<Error>>;     // Only on resources
}

/// One element to change, which may not exist yet. It has the same methods, for the elements inside it.
impl<T> Edit<T> {
    fn set(self, value: impl ValueOf<T>) -> Result<(), Vec<Error>>;
    fn remove(self) -> Result<bool, Vec<Error>>;
}

/// A repeating element to change.
impl<T> Many<T> {
    fn at(self, index: usize) -> Edit<T>;
    fn add(self, value: impl ValueOf<T>) -> Result<(), Vec<Error>>;
    fn set(self, values: impl IntoIterator<Item = impl ValueOf<T>>) -> Result<(), Vec<Error>>;
    fn remove(self) -> Result<bool, Vec<Error>>;
}
```

- **Values:** a `New<HumanName>` fits only a HumanName, and each primitive takes what the table below shows.
  An `Object` fits any primitive but `PlainText`, as its metadata. `patient.birth_date().extension()` edits it too.
  A list has values of one type, so add an item with only metadata after the others: `name.given().add(object)`.
- **Checked only when it runs:** formats, such as `"yesterday"` for a date, whether an item exists, one type for each choice,
  and each element given once.
- **Kept for later:** an `Edit` borrows the one around it, so keep both: `let mut name = patient.name().at(0); let mut period = name.period();`.
- **Names:** `birthDate` is `birth_date`, `type` is `r#type`, and `Patient.contact` is `PatientContact`.
- **By URL:** `Extension::read(patient.generic().extension(url)?)` turns a generic element into its class. A nested type, such as `Patient.contact`, has no `read`, as an `Element` doesn't tell its name.
- **No class:** the abstract types, such as `DomainResource`. Each class has their elements itself.
- **Nested resources** are read as the generic `Resource`: `Patient::read(entry.resource()?)`. To edit one: `Patient::edit(bundle.entry().at(0).resource())`.
- **Codes** are text: `.gender("M")` compiles, and [`validate`](#codes) reports it.

Primitives share seven classes:

| Class | For | Reads | Takes |
|---|---|---|---|
| `Text` | `string`, `code`, `uri` and the other text types | | text |
| `PlainText` | text that can't have extensions: each `id`, `Extension.url` and `Narrative.div` | | text |
| `Boolean` | `boolean` | `value()`: `bool` | `bool` |
| `Integer` | `integer`, `positiveInt`, `unsignedInt` | `value()`: `i32` | `i32` |
| `Decimal` | `decimal` | `as_f64()`, not `value()`, as it isn't exact | text, `i32` |
| `Date` | `date`, `dateTime`, `instant` | `value()`: `DateTime` | text |
| `TimeOfDay` | `time` | `value()`: `Time` | text |

- Each also has `text()`, the exact text, and `generic()` like any class. All but `PlainText` have `extension()`.
- An item that is `null` in the JSON is still there: it has no `text()` or `value()`, but its extensions can be read.
- A date written with JSON escapes has no `value()`, as in [Reading](#reading).

### From `r4.txt` to classes

```text
Patient  DomainResource
  birthDate    0..1  date                fn birth_date(&self) -> Option<Date<'a>> { self.0.get("birthDate").map(Date) }
  name         0..*  HumanName           fn name(&self) -> impl Iterator<Item = HumanName<'a>> { self.0.all("name").map(HumanName) }
  deceased[x]  0..1  boolean dateTime    enum PatientDeceased<'a> { Boolean(Boolean<'a>), DateTime(Date<'a>) }
```

The crate's `build.rs` writes them each time `r4.txt` changes, before the compiler runs. It reads the file with the parser's own `src/meta.rs`, so both agree on what R4 is.
The file is the same each time, byte for byte, and isn't committed.
The seven primitive classes, `New`, `Edit` and `Many` are written by hand. `cargo doc --open -p ironfly-typed` shows the classes.

## Anonymizer

A separate crate, `ironfly-anonymizer` in `poc/anonymizer/`, removes personal data by the rules of [Microsoft's tool](https://github.com/microsoft/Tools-for-Health-Data-Anonymization):

```json
{
  "fhirPathRules": [
    { "path": "nodesByType('HumanName').use", "method": "keep" },
    { "path": "nodesByType('HumanName')", "method": "redact" },
    { "path": "nodesByType('date')", "method": "dateShift" }
  ],
  "parameters": { "dateShiftKey": "123" }
}
```

```text
"name": [{ "use": "official", "family": "Chalmers" }]   ->   "name": [{ "use": "official" }]
"birthDate": "2000-01-01"                               ->   "birthDate": "2000-02-11"
```

```rust
let rules = Rules::new(rules_json)?;                     // Err: the first rule it can't follow
let anonymous = rules.anonymize(patient_json, today)?;   // `today` in days since 1970-01-01, to know who is over 89
```

Both errors are text. The library has no files, network, processes or clock: the command line and the web page only call it.

- **The first rule that matches an element decides,** also for everything inside it. Later rules skip it.
- **Each nested resource** has the rules applied on its own: `Patient.name` also means the Patients in a Bundle.
  Paths from the resources around it, such as `Bundle.entry.resource.name`, go first, wherever they are in the list: after `Patient.name` with `redact`, `Bundle.entry.resource.name` with `keep` still keeps the names in a Bundle. Microsoft's tool does so too.
- **Redacting what is around a resource doesn't redact the resource:** after `Bundle.entry` with `redact`, the Patient in it still has its name. Use rules for what is inside, such as `nodesByType('HumanName')`. Microsoft's tool does the same.
- **An element left empty** is removed, and so is an extension left without its `url` or value, which R4 [doesn't allow](https://hl7.org/fhir/R4/extensibility.html#Extension).
- **`meta.security`** of each resource, except contained ones, tells what was done to it, such as `REDACTED`. What `Bundle.entry.resource.name` did is only told in the Bundle, as in Microsoft's tool.

**What it can't follow is an error,** never ignored: ignoring a rule would leak what it hides. So only these work:

| Path | Matches |
|---|---|
| `Patient`, `Resource` | Each Patient, or each resource |
| `Bundle.entry.resource.name`, `Medication.contained` | Also into nested resources. A whole one is without those inside it, and stays, though empty |
| `Patient.contact.name`, `Resource.id` | That element. `Observation.value` is the choice `value[x]`, of any type |
| `nodesByType('HumanName')`, also after `Patient.` | Every element of that type, except those of nested resources |
| `.where(city='KeepTest')`, `.where(id.exists())` | Only those with this text, or with this element |

- **An element or a resource R4 doesn't have,** such as `Patient.nmae`, matches nothing, as in Microsoft's tool: its own sample rules have some. So check the result.
- **A type that no element has,** such as `nodesByType('Date')` for `date`, is an error. In Microsoft's tool it matches nothing, so the dates stay readable.

| Method | What it does |
|---|---|
| `keep` | Nothing |
| `redact` | Removes the value, or leaves the part that a parameter below allows |
| `dateShift` | Moves a date by up to 50 days, the same for a whole file, and sets its time to 0. The days come from `dateShiftKey` and the `id` of the outermost resource. A date without a day is redacted, as is one over 89 years ago. Anything but a date is an error |
| `cryptoHash` | HMAC-SHA256 with `cryptoHashKey`: see [Hashing](#hashing) |
| `substitute` | Puts `replaceWith` there, but keeps what an earlier rule decided inside it, except in a nested resource. A decimal needs quotes: `"75.50"`. For a whole resource it is an error, as it is if what was kept has extensions or list items inside |
| `generalize` | Only for an integer: `"cases": { "$this>=0 and $this<20": "20" }`. The first case that holds decides. One without a case is removed |

| Parameter | What `redact` leaves |
|---|---|
| `enablePartialDatesForRedact` | The year of a `date` or `dateTime`, unless over 89 years ago |
| `enablePartialAgesForRedact` | An `Age` up to 89 |
| `enablePartialZipCodesForRedact` | The first three characters of a `postalCode`, unless in `restrictedZipCodeTabulationAreas`. Every other digit becomes 0, but letters stay |

- **The `id` counts as it is when the first `dateShift` rule matches** in the outermost resource, or after all rules if none does there. In Microsoft's tool, a rule that changes the `id` later can still change the days, so that dates in one file move differently.
- **What `dateShift` can't move,** such as a name, is an error, also in an extension on a date, except its `url`. Microsoft's tool leaves such a value readable, and no later rule removes it. For extensions, put a rule before.
- **A value can't go without what is inside it:** if an earlier rule keeps the extension on a `birthDate`, then `redact` on the `birthDate` is an error. Microsoft's tool removes only the date. Ironfly [can't yet](api-requests.md#remove-a-value-but-not-its-metadata).
- **A key is needed** by each method that uses one. Microsoft's tool makes up a random one instead.
- **`processingErrors`:** if a rule can't do its work, such as `generalize` on a name, `raise` gives the error and `skip` an empty resource.

### Hashing

With the `cryptoHashKey` `123`, in lowercase hex:

```text
"id": "23"                  ->   "id": "c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d"
"reference": "Patient/23"   ->   "reference": "Patient/c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d"
```

In `Reference.reference`, only the id is hashed, so it still leads to its resource:

| Reference | Result |
|---|---|
| `Patient/23`, `http://x.org/fhir/Patient/23/_history/2` | `Patient/c846…`, `http://x.org/fhir/Patient/c846…/_history/2` |
| `#p1`, but `#` alone stays | `#a10e…`, the hash of `p1` |
| `urn:uuid:c757…`, `urn:oid:1.2.3` | `urn:uuid:2497…`, `urn:oid:e7ea…`, the hash of what follows the second colon |
| Any other, such as `Nonsense/23`, `Patient/a_b` or `Patient?identifier=5` | The hash of the whole text |
| `http://x.org/fhir/Patient/23/Observation/5`, with another type before | The hash of the whole text, or `23` would stay readable |

- **On an element with others inside,** such as `Observation.subject`, it hashes each value inside: also `type` and `display`.
- **What can't hold a hash is an error:** a date, a number, a boolean, or the `url` of an extension, which R4 [needs absolute](https://hl7.org/fhir/R4/extensibility.html#Extension).

### Command line

```sh
cargo run --release --bin anonymize -- -i patients -o anonymous -c rules.json
```

anonymizes each `.json` file of a folder. The options are those of Microsoft's tool, in this order.

- **An error in one file** doesn't stop the others. It gets no result, and the exit code is 1. It is 2 if nothing could start, such as with a wrong rule.
- **No file is overwritten:** one that exists is an error, so naming one folder twice doesn't lose the input.

### Web page

```sh
cargo run --release --bin page   # then open http://127.0.0.1:8080
```

shows the rules, the input, Ironfly's result and Microsoft's side by side, with the lines that differ marked and counted. It runs again after each change. A click on the strip at the left hides the rules, or shows them again.

- **The other tool** is the first of `poc/anonymizer/tools.txt`: see the [test stand](test-stand.md#anonymizer). The page can only name it, never send a command.
  If it runs for over 30 seconds, it is stopped, and the page says so.
- **Only for this computer:** it listens on `127.0.0.1`, loads nothing from elsewhere, and refuses a request whose `Host` or `Origin` isn't its own, so another website can't use it.
- **Patient data** is in `target/` while a tool reads it, and is deleted after the run.

## Validator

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

### Rules

R4 has 239 rules, called [invariants](https://hl7.org/fhir/R4/conformance-rules.html#constraints), such as `per-1`: a Period must not end before it starts.
`rules.txt` lists them all, generated from the official definitions like `r4.txt`. They are written in FHIRPath, which Ironfly doesn't have, so `types.rs` and `resources.rs` have 178 of them in Rust.

- **Checked:** those of data types, `DomainResource` and `Bundle`, of resources that hold data, such as `obs-6` of Observation, and of most that define something, such as Questionnaire and ValueSet.
- **Not checked:** those of StructureDefinition and ElementDefinition, TestScript and TestReport, and ImplementationGuide, and `ctm-1` of CareTeam. An issue `UNCHECKED_RULES` names them where they would apply.
- **Dates** of different precision are only wrong if every reading is: `2012-03` to `2012` is fine, `2012-03` to `2012-02` isn't. Without a zone on both, only the day counts.
- **Narrative** (`txt-1`, `txt-2`) is read as XML, and may only have the elements and attributes that [R4 allows](https://hl7.org/fhir/R4/narrative.html#xhtml). So `&nbsp;` is an error, as R4 has no HTML entities: `&#160;` is right.
- **A contained resource** needs no narrative, so `dom-6` leaves it out.
- **Checked against the HL7 validator:** the [test stand](test-stand.md#validator) lists where it differs.

### Followed references

```json
"contained": [{ "resourceType": "Medication", "id": "m1" }], "subject": { "reference": "#m1" }
```

is `INVALID_REFERENCE Observation.subject`, which `validate` alone [can't tell](#references).

- **`#m1`** leads to a contained resource. If there is none, that is `ref-1`.
- **`urn:uuid:…`**, or any other text that says no type, leads to the entry of the Bundle with that `fullUrl`. If there is none, nothing is reported: it may be elsewhere.
- **A `type`** that isn't the one it leads to is an error too.

### Command line

```sh
cargo run --release --bin validate -- -i patients -o outcomes
```

checks each `.json` file of a folder, or one file, and prints its issues. With `-o`, it also writes each outcome to that folder, under the same name. `-tx` comes last, and names a [terminology server](#terminology-server).

- **The exit code** is 1 if a file has an error, or couldn't be read or written. It is 2 if nothing could start.
- **No file is overwritten,** as in the [anonymizer](#command-line).

### Terminology server

```sh
cargo run --release --bin validate -- -i patients -o outcomes -tx https://tx.fhir.org/r4
```

also asks that server about the codes R4 doesn't list, as [`validate_with`](#terminology) does:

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

### Web page of the validator

```sh
cargo run --release --bin validate-page   # then open http://127.0.0.1:8080
```

shows the resource at the left, with line numbers, and at the right Ironfly's issues above those of the HL7 validator, the worst first.

- **Lines with an issue** are marked: red for an error, amber for a warning, a gray bar for information. A click on an issue selects its line.
- **`only here`** marks an error or warning when the other list has nothing of the same rule at the same path, nor anything else there except another rule. Each heading counts them: `6 errors, 2 warnings · 1 only here`. Information isn't compared.
- **Ironfly checks after each change.** The other tool starts 0.8 s after the last one, and needs 10 to 30 s. It is stopped after 120 s.
- **The other tool** is the first of `poc/validator/tools.txt`. Another port, tools file and limit can follow: `-- 8081 my-tools.txt 60`.
- **No terminology server:** the page never sends anything to the Internet, so codes such as LOINC's are only counted.
- **Only for this computer,** and patient data is deleted after a run, as on the [anonymizer's page](#web-page), whose server it uses.

## Errors

The parser reports every error in one run, and never repairs or drops input: it returns a resource or errors, never both.

```rust
pub fn parse(json: &str) -> Result<Resource, Vec<Error>>;
pub struct Error { pub category: Category, pub path: String, pub message: String }
pub enum Category { MalformedJson, DuplicateKey, .. } // Prints as MALFORMED_JSON
```

Each error has a category, a path, and a message. A path counts items from 0: `Bundle.entry[3].resource.name[0].given[1]`.
Errors come in the order of the JSON.
The categories are ours, not FHIR's. A new one breaks a `match` over all of them, so that none is missed.

- **Malformed JSON** stops the parser at once: after it, positions mean nothing. So does a duplicate key, or JSON over a [limit](#limits).
- **An element with an error** isn't checked further, but the elements beside it, and the other items of its array, are.
- **A resource without a valid `resourceType`** isn't checked at all: without a type, its elements mean nothing.
- **One error per mistake:** a second choice is `MULTIPLE_CHOICES`, and its value isn't checked.
  An extension whose `url` has an error isn't also missing one.

| Category | Example |
|---|---|
| `MALFORMED_JSON` | Bad syntax |
| `DUPLICATE_KEY` | `"active": true, "active": true` |
| `TOO_LARGE` | Nesting over 100 levels, or over another [limit](#limits) |
| `MISSING_RESOURCE_TYPE` | No `resourceType` |
| `UNKNOWN_RESOURCE` | `"resourceType": "Patients"` |
| `UNKNOWN_ELEMENT` | `favouriteColour` on Patient |
| `INVALID_TYPE` | `"active": "true"`, or `"contained": ["x"]` |
| `EMPTY_ELEMENT` | `"name": [{}]`, or `"name": []` |
| `INVALID_CHOICE` | `valueAddress` on Observation, or `value` without a type |
| `MULTIPLE_CHOICES` | `valueString` and `valueInteger` together |
| `INVALID_CARDINALITY` | An array for `birthDate`, or an object for `name` |
| `METADATA_MISMATCH` | Two `given`, but one `_given` |
| `INVALID_PRIMITIVE` | `"birthDate": "yesterday"` |
| `INVALID_EXTENSION` | No `url`, or `"url": "race"` outside a complex extension |

Edits have one more:

| Category | Example |
|---|---|
| `INVALID_PATH` | `name[0].family` on a Patient without names, or `add` on `birthDate` |

`validate` has its own:

| Category | Example |
|---|---|
| `MISSING_ELEMENT` | No `status` on Observation |
| `INVALID_REFERENCE` | A Medication as the `subject` of an Observation |
| `INVALID_CODE` | `"gender": "M"` |
| `UNCHECKED_CODE` | A hospital's own code, which the server [`validate_with`](#terminology) asks doesn't know |

## Limits

A short text can need far more memory than its size: without a limit, 10 MB of `0,0,0,...` deep inside extensions took 4.2 GB.

| Limit | Most allowed | Largest of 3,469 real files |
|---|---|---|
| Size | 100 MB (100,000,000 bytes) | 57 MB |
| Values: each object, array, string, number, boolean and null, but not keys | 3,000,000 | 1,341,098 |
| Nesting | 100 levels | 26 |

The files are Synthea's patients and the official R4 examples.
JSON over a limit is `TOO_LARGE`, not `MALFORMED_JSON`, as R4 keeps [`too-long`](https://hl7.org/fhir/R4/valueset-issue-type.html) apart from `structure`.

The limits are constants in `src/json.rs`. The caller may be able to set them later.
