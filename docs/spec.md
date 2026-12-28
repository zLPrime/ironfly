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
| [FHIRPath](#fhirpath) | Optional: finds elements with a path, such as `name.given.first()` |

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

## FHIRPath

A separate, optional crate, `ironfly-fhirpath` in `fhirpath/`, that finds elements of a resource with a [FHIRPath](https://hl7.org/fhirpath/N1/).

```rust
let path = Path::new("name.where(use = 'official').given")?;
for item in path.evaluate(&patient)? {
    item.text()                                // Some("Peter"), then Some("James")
}

Path::new("name.nmae")                         // Err: 5: R4 has no element nmae
Path::new("name.trace('x')")                   // Err: 5: trace isn't supported
Path::new("name.given and true")?.evaluate(&patient)  // Err: 11: needs one item, not 2
```

It uses only the public API of `ironfly`, and reads R4's names and types from `meta/r4.txt`.

```rust
impl Path {
    fn new(text: &str) -> Result<Path, Error>;
    fn evaluate<'a>(&self, on: impl Into<Item<'a>>) -> Result<Vec<Item<'a>>, Error>;

    // The same, with constants and functions.
    fn new_with(text: &str, context: &Context) -> Result<Path, Error>;
    fn evaluate_with<'a>(&self, on: impl Into<Item<'a>>, context: &Context) -> Result<Vec<Item<'a>>, Error>;
}

/// One item of a result: found in the resource, or computed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Item<'a> {
    Resource(&'a Resource),                    // Also a nested one, as in contained
    Element(&'a Element),
    Boolean(bool),                             // name.exists()
    Integer(i32),                              // %rowIndex
    String(String),                            // 'A', name.given.join(' ')
    Decimal(String),                           // 0.5, 1 / 3: the exact text, such as 75.50
    Date(String),                              // birthDate.value, as precise as its text: 1974-12
    DateTime(String),                          // Also that of an instant
    Time(String),                              // 18:12:00
}

impl Item<'_> {
    fn text(&self) -> Option<Cow<str>>;        // As Element::text. A Boolean is true or false
    fn as_bool(&self) -> Option<bool>;         // Of a Boolean, or of an element such as active
}
```

- **A result is a list,** in the order of the JSON. Nothing found is an empty list, not an error.
- **An element stays one:** `name.given` gives each `given` with its extensions and type. Only what no element holds is computed.
- **Numbers and dates are text,** so none loses digits or precision. A program can give one: `Item::Date("1978-03-12".into())`.
  Where a path uses one that R4 doesn't allow, such as `Item::Date("yesterday".into())` or a time of day without a zone in a `DateTime`, that is an error.
- **`evaluate` starts anywhere:** from a `&Resource`, an `&Element` or an `Item`. So the table maker finds each `name`, then evaluates `family` on it.

### Constants and functions

```rust
let mut context = Context::new();
context.constant("name_use", "official");      // Or a bool, i32 or String
context.constant("rowIndex", 0);
context.constant("born", Item::Date("1978-03-12".into()));
context.function("getReferenceKey", 0..=1, |input, arguments| {   // Up to one argument
    reference_keys(input, arguments.first())   // Ok(the items), or Err(why)
});

let names = Path::new_with("name.where(use = %name_use)", &context)?;
let index = Path::new_with("%rowIndex", &context)?;
for (i, name) in names.evaluate_with(&patient, &context)?.into_iter().enumerate() {
    context.constant("rowIndex", i as i32);    // Replaces it
    index.evaluate_with(name, &context)?       // 0, then 1
}
```

```rust
impl Context {
    fn new() -> Context;
    fn constant(&mut self, name: &str, value: impl Into<Item<'static>>);
    fn function(&mut self, name: &str, arguments: RangeInclusive<usize>,
        function: impl for<'a> Fn(&[Item<'a>], &[&str]) -> Result<Vec<Item<'a>>, String> + 'static);
}
```

- **`new_with` checks the names,** so `%wrong_name` is an error before any resource is read. `evaluate_with` takes the values. If its context lacks a name of the path, that is an error too, even where the path doesn't get that far.
- **A function gets every item before its dot,** or without a dot, the item the path is evaluated on, or in `where` the one it tests.
- **Its arguments are types or text:** `getReferenceKey(Patient)` and `nodesByType('HumanName')` both give the bare name. `Pateint`, any other argument and a wrong number of them are errors of `new_with`.
- **A function named like one of FHIRPath's** replaces it.
- **No constant is predefined,** so `%resource` and `%ucum` are errors until they are given. A constant can't be an element.

### Errors of a path

```rust
pub struct Error { pub at: usize, pub message: String }   // Prints as 5: trace isn't supported
```

`at` is the byte in the path where the problem is, from 0. There are no categories, as no program needs them yet.

| From `Path::new` | |
|---|---|
| `name.`, `@@`, `'\u+041'` | Not a FHIRPath |
| `name.trace('x')`, `a \| b`, `$index`, a comment | Not supported, or no FHIRPath either |
| `ofType(System.Quantity)` | Not supported, as there are no quantities yet |
| `name.nmae`, `Pateint.name`, `ofType(string1)` | R4 has no such element or type |
| `ofType(DomainResource)` | [Only concrete types](https://hl7.org/fhir/R4/fhirpath.html#functions) |
| `%wrong_name` | No such constant |
| `name.first(1)` | A wrong number of arguments |
| `2147483648` | Too large for an integer. `2147483648.0` works |
| `@2012`, `5 'mg'` | No dates or quantities yet, but a constant can be a date |
| Brackets inside each other over 100 levels | Too deep |

| From `evaluate` | |
|---|---|
| `name.given and true`, with two `given` | More than one item where one is needed |
| `name.where(family)` | [Not a boolean](https://hl7.org/fhirpath/N1/#wherecriteria-expression-collection) |
| `Encounter.status` on a Patient | [Another type](https://hl7.org/fhirpath/N1/#path-selection) |
| `name.join(',')`, `name = name` | Doesn't work on a HumanName |
| `Observation.valueQuantity` | [R4 names it `value`](https://hl7.org/fhir/R4/fhirpath.html#polymorphism), so `value.ofType(Quantity)` |
| `1 + 'a'`, `-'a'`, `birthDate + 1`, `1 < 'a'`, `active < true` | [Types that don't fit](https://hl7.org/fhirpath/N1/#comparison) |
| `value.value > 5`, where the value is `1e99999999999999999999` | An exponent over 19 digits |
| `value > 5`, `value = 5`, with a Quantity | No units yet. `value.value > 5` ignores the unit |
| `value.lowBoundary()`, with a Quantity | No quantities yet. `value.value.lowBoundary()` works |

**The gap:** a name that R4 has, but not there, such as `birthDate.family`, gives nothing, not an error. `valueQuantity` is an error only on an element that has it.
An exact check needs to know the type of every step. The element doesn't tell it for a `Patient.contact`, and `value.low` is right if only some of the values are a Range.

### What it supports

| Path | Result |
|---|---|
| `name.given` | Every `given` of every `name` |
| `Patient.name`, `Resource.id` | The same as `name` and `id`, if the resource is one. `` `Patient`.name `` too |
| `` text.`div` `` | A name that is also an operator needs backticks |
| `name[0]`, `name[%i]` | Counted from 0. Nothing if there is no such item, as with `name[-1]` |
| `$this` | In `where` and `exists`, the item it tests. Elsewhere, the one the path is evaluated on |
| `name.where(use = 'official')` | The items for which it is `true`. If it is empty, the item is left out |
| `name.exists()`, `name.exists(use = 'official')`, `name.empty()` | One boolean |
| `name.first()` | The same as `name[0]` |
| `value.ofType(Quantity)` | Also an Age, which is a Quantity. But a `code` [isn't a `string`](https://hl7.org/fhir/R4/fhirpath.html#functions) |
| `ofType(FHIR.code)`, `ofType(String)`, `ofType(System.String)` | A type can [name its model](https://hl7.org/fhirpath/N1/#models). `System` has those of computed values, such as `name.family.value`. No element has one |
| `extension('http://…')` | The extensions with exactly this URL |
| `active.not()` | The other boolean. Nothing stays nothing |
| `name.given.join(', ')`, `name.given.join()` | [One text](https://github.com/HL7/FHIRPath/blob/master/input/pages/index.md#joinseparator-string--string). Nothing stays nothing |
| `1`, `0.50` | An integer, and a decimal with its exact text |
| `'it\'s'`, `true`, `false` | The value. In a text, `\p` is [only `p`](https://hl7.org/fhirpath/N1/#string), but `\u` needs four digits, as in HL7's tests |

**`=` and `!=`**

| Path | Result |
|---|---|
| `gender = 'male'` | `true` or `false`. Every type that is text in JSON, but not a date or time, compares as text |
| `1.10 = 1.1`, `1 = 1.0` | `true`: [numbers compare by value](https://hl7.org/fhirpath/N1/#equals), exactly, however many digits they have |
| `gender = 'male'` without a `gender` | Nothing |
| `name.given = 'Peter'`, with two `given` | `false`, as [the numbers differ](https://hl7.org/fhirpath/N1/#equals). With as many on each side, in order |
| `active = 'true'`, `name = 'Peter'`, `birthDate = '1974-12-25'` | `false`, as the types differ |

**`<`, `<=`, `>` and `>=`** compare two numbers, two texts, or two dates or times. Texts compare by their Unicode values, so `'B' < 'a'`. More than one item on a side is an error.

**Dates and times,** with every one of these operators:

| Compared | Result |
|---|---|
| `2012` and `2013-03` | Different: [the years decide](https://hl7.org/fhirpath/N1/#datetime-equality) |
| `2012` and `2012-03`, `2012-03-01` and `2012-03-01T10:00:00Z` | Nothing, as it depends on the rest |
| `10:30:31` and `10:30:31.0` | Equal: seconds are one number with their fraction |
| `10:00:00+02:00` and `08:00:00Z` on one day | Equal: the same moment |
| `2012-03-01` and `2012-02-29T23:00:00-05:00` | The first is later. A date has no zone, so it is read in that of the other. [FHIRPath leaves this open](https://hl7.org/fhirpath/N1/#datetime-equality) |
| A date and a time of day | Of different types, so `=` is `false` and `<` an error |

R4 has no time of day without a zone in a dateTime, so two times always compare, and the zone of the computer never matters.

**`+`, `-`, `*` and `/`** take one number on each side, or nothing, which gives nothing.

| Path | Result |
|---|---|
| `1 + 2`, `2 * 3` | An integer: `3`, `6` |
| `0.1 + 0.2`, `1 + 0.50` | A decimal, exact: `0.3`, `1.50` |
| `3 / 2`, `4 / 2` | [Always a decimal](https://hl7.org/fhirpath/N1/#division), without zeros at the end: `1.5`, `2` |
| `1 / 3`, `2 / 3` | Rounded to the 28 digits FHIRPath [requires](https://hl7.org/fhirpath/N1/#decimal). Only a division rounds |
| `1 / 0` | [Nothing](https://hl7.org/fhirpath/N1/#division) |
| `2147483647 + 1` | [Nothing](https://hl7.org/fhirpath/N1/#math-2), as it is too large for an integer |
| `value.value + 1`, where the value is `1e100` or `1e-100` | Nothing: a number or a result that needs over 38 digits, written out |
| `'a' + 'b'` | `'ab'` |
| `-1`, `-value.value`, `+1` | The number with its sign changed, or as it is |
| `-2147483648` | The smallest integer, though `2147483648` alone is too large for one |

**`lowBoundary()` and `highBoundary()`** give the least and the greatest that a value can mean, as only its digits are known. They come from the [draft of FHIRPath](https://github.com/HL7/FHIRPath/blob/master/input/pages/index.md#lowboundaryprecision-integer-decimal--quantity--date--datetime--time), not from the normative one.

| Value | `lowBoundary()` | `highBoundary()` |
|---|---|---|
| `1.0`, as half of the last digit is unknown | `0.95000000` | `1.05000000` |
| `-1.587` | `-1.58750000` | `-1.58650000` |
| `1`, which becomes a decimal | `0.50000000` | `1.50000000` |
| `9.5e2` | `945.00000000` | `955.00000000` |
| The date `1970-06` | `1970-06-01` | `1970-06-30` |
| The dateTime `2010-10-10`: it has no zone, so it gets [the widest](https://github.com/FHIR/sql-on-fhir.js/blob/main/tests/fn_boundary.json) | `2010-10-10T00:00:00.000+14:00` | `2010-10-10T23:59:59.999-12:00` |
| `2010-10-10T10:00:00+02:00`, which keeps its own | `2010-10-10T10:00:00.000+02:00` | `2010-10-10T10:00:00.999+02:00` |
| `12:34:00`, `12:34:00.5` | `12:34:00.000`, `12:34:00.500` | `12:34:00.999`, `12:34:00.599` |
| `12:34:00.123456`: more exact than milliseconds, so it stays | `12:34:00.123456` | `12:34:00.123456` |

Both can take a precision:

| Path | Result |
|---|---|
| `1.587.lowBoundary(6)`, `1.587.highBoundary(2)` | `1.586500`, `1.59`: so many places after the point. Without it, 8 |
| `0.0034.highBoundary(1)`, `(-0.0034).lowBoundary(1)` | `0.1`, `-0.1`: always rounded outward, so that the value is between them. HL7's tests expect 0, but the draft doesn't say so |
| `lowBoundary(4)`, `(6)`, `(8)` of a date | So many digits: a year, a month, a day. It can also cut: `2014-05-20` is `2014-05`, for both |
| `lowBoundary(14)`, `(17)` of a dateTime, also those of a date | Seconds, milliseconds |
| `lowBoundary(6)`, `(9)` of a time | Seconds, milliseconds |

**The result is nothing** for:

- **Any other precision,** such as 5, 17 or -1 digits for a date, or -1 or over 28 places for a number. So a mistake in it isn't noticed. The draft says so only if it is too large. Hours or minutes alone, such as 10 digits for a dateTime, are nothing too, as R4 has none.
- **A boundary with over 38 digits,** written out and before it is rounded: that of a number with 38 has one more.

Anything else than a number, a date or a time is an error, also a Quantity, as there are no quantities yet. So is a precision that isn't an integer, such as `'1'` or `1.0`.

**[What binds stronger](https://hl7.org/fhirpath/N1/#operator-precedence):** `.` and `[]`, then a sign, then `*` and `/`, then `+` and `-`, then `<` and the like, then `=`. So `-1.exists()` is `-(1.exists())`, an error. Operators of the same strength go from left to right.

**`and` and `or`** also take nothing: `false and` nothing is `false`, `true or` nothing is `true`, and otherwise the result is nothing. [One item that isn't a boolean](https://hl7.org/fhirpath/N1/#singleton-evaluation-of-collections) counts as `true`. `and` binds stronger than `or`, and `=` stronger than both.

**A primitive with only an extension,** such as a `given` that is `null`, is an item: `exists()` is `true`. Where a value is needed, as in `=`, `and` and `join`, it counts as nothing. The specification doesn't say so.

**`birthDate.value`** is the primitive's value without its metadata, as [R4 has it](https://hl7.org/fhir/R4/fhirpath.html#functions).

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
