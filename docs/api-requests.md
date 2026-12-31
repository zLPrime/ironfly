# API requests

What programs built on Ironfly miss in its [API](spec.md#reading). They come from the [proofs of concept](plan.md#phase-7-proofs-of-concept), which never change the API themselves.
None is agreed on.

Add one even if there is a way around it: the call that is missing, what it is for, and how the program manages without it.
Copy that code here and link to its file, on the line before. `cargo test` fails once the two differ, so copy it again after a change.
When one is accepted, it becomes a stage in the plan. When one is refused, [Decisions](plan.md#decisions) says why. Then delete its section.

| Request | For | Without it |
|---|---|---|
| [Remove a value, but not its metadata](#remove-a-value-but-not-its-metadata) | Anonymizer | Left out |
| [Every element with its path](#every-element-with-its-path) | Anonymizer, validator | A walk of its own, and slower |
| [Whether R4 has a type](#whether-r4-has-a-type) | Anonymizer, table maker | Reads a file that only this repository has, or lists the primitive ones |
| [A value from JSON text](#a-value-from-json-text) | Anonymizer | A conversion of its own, and a decimal needs quotes |
| [An element's name in JSON](#an-elements-name-in-json) | Anonymizer | Compares name and type |
| [Where an error is in the text](#where-an-error-is-in-the-text) | Validator | Reads the text again |
| [Which types a reference allows](#which-types-a-reference-allows) | Validator | Edits a copy and validates it |
| [Where R4 defines an element](#where-r4-defines-an-element) | Validator | Guesses it from the names around |
| [Whether a Quantity is a SimpleQuantity](#whether-a-quantity-is-a-simplequantity) | Validator | Lists the 55 places |
| [One type for resources and elements](#one-type-for-resources-and-elements) | Validator | An enum of its own |
| [Compare dates](#compare-dates) | Validator, FHIRPath | Computes days and zones itself |
| [What a type is based on](#what-a-type-is-based-on) | Validator | A list of names |
| [The questions of a resource](#the-questions-of-a-resource) | Validator | Validates with answers it makes up |
| [Find an item by what is in it](#find-an-item-by-what-is-in-it) | Validator | A filter of its own |
| [Print an error](#print-an-error) | Anonymizer, validator, table maker | Each writes it itself |
| [What a reference leads to](#what-a-reference-leads-to) | Anonymizer, validator, table maker | Each splits it, or searches the Bundle itself |
| [Read JSON that isn't a resource](#read-json-that-isnt-a-resource) | Anonymizer, table maker | Parses it as a resource, to find equal keys |
| [The type of an item](#the-type-of-an-item) | Table maker | A copy of the function in `ironfly-fhirpath` |
| [The type that a path finds](#the-type-that-a-path-finds) | Table maker | Two types in a column are only found once both have a value |
| [A constant from JSON](#a-constant-from-json) | Table maker | Puts it into a Parameters, and lists the types |

## Remove a value, but not its metadata

```rust
patient.remove_value("birthDate")?;
```

```text
"birthDate": "1974-12-25", "_birthDate": { "id": "a" }   ->   "_birthDate": { "id": "a" }
```

**For** the anonymizer's `redact`, when an earlier rule keeps an extension on the value, such as the time of birth on a `birthDate`. `remove` takes both, and `set` with an `Object` keeps the value.

**Without it,** the anonymizer refuses such rules. Microsoft's own tests and sample rules have none.

**A way around it is too complicated:** no call turns an `Element` into an `Input`, so everything around the value has to be copied into an `Object`, element by element. The metadata of other values is set afterwards, as an `Object` can't hold both.
It gives the right result, but takes 17 s instead of 0.2 for 1,500 names with an extension on each. Copying the whole resource only once is faster, but has to repeat R4's rules on empty elements and extensions.

This is the core of it, from [remove_value.rs](../poc/anonymizer/tests/remove_value.rs):

```rust
fn object<'a>(&mut self, elements: impl Iterator<Item = &'a Element>, start: &str) -> Object {
    let elements: Vec<_> = elements.collect();
    let mut object = Object::new();
    for items in elements.chunk_by(|a, b| a.name() == b.name()) {
        let Some(first) = items.first() else { continue };
        let name = format!("{start}{}", first.name());
        let repeats = self.lists.contains(name.as_str());
        let mut new: Vec<Input> = Vec::new();
        for (i, element) in items.iter().enumerate() {
            let path = if repeats {
                format!("{name}[{i}]")
            } else {
                name.clone()
            };
            if let Some(resource) = element.resource() {
                new.push(resource.clone().into());
                continue;
            }
            let inner = self.object(element.children(), &format!("{path}."));
            match element.text().filter(|_| path != self.removed) {
                Some(text) => {
                    if element.children().next().is_some() {
                        self.metadata.push((path, inner));
                    }
                    new.push(text.into_owned().into());
                }
                None => new.push(inner.into()),
            }
        }
        let new = if repeats { new.into() } else { new.remove(0) };
        object = object.with(&json_name(first), new);
    }
    object
}
```

## Every element with its path

```rust
for (path, element) in patient.walk() { .. }   // name[0].given[1]
```

**For** each rule of the anonymizer: `nodesByType('HumanName')` finds elements at any depth, and `set` and `remove` need their paths. `children()` reaches them all, but doesn't tell whether an element repeats, so whether its path is `name[0]` or `name`.

**Without it,** the anonymizer asks an empty resource, where `remove("name[0]")` gives `false`, but `remove("birthDate[0]")` an error. A Bundle of 5,000 Patients takes 2.8 s instead of 1.2.

This is the core of it, from [walk.rs](../poc/anonymizer/src/walk.rs):

```rust
fn inside<'a>(
    elements: impl Iterator<Item = &'a Element>,
    start: &str,
    asked: &str,
    empty: &mut Resource,
    found: &mut Vec<(String, &'a Element)>,
) {
    let elements: Vec<_> = elements.collect();
    for items in elements.chunk_by(|a, b| a.name() == b.name()) {
        let Some(first) = items.first() else { continue };
        // `name[0]` but `birthDate`. Only asking for an item tells: it is an error if the element doesn't repeat.
        let mut asked = format!("{asked}{}", json_name(first));
        let repeats = empty.remove(&format!("{asked}[0]")).is_ok();
        asked.push_str(if repeats { "[0]." } else { "." });
        for (i, element) in items.iter().enumerate() {
            let mut path = format!("{start}{}", element.name());
            if repeats {
                path.push_str(&format!("[{i}]"));
            }
            let start = format!("{path}.");
            found.push((path, *element));
            inside(element.children(), &start, &asked, empty, found);
        }
    }
}
```

**Less would do:** with only `Element::repeats()`, the caller's own walk is short.

**The validator** uses the same file. It also needs to go into nested resources, which `walk` leaves to its caller.

## Whether R4 has a type

```rust
Element::is_type_name("date")   // true, but false for "Date"
```

**For** the anonymizer to refuse `nodesByType('Date')`, which would match nothing and leave the dates readable.

**Without it,** the anonymizer reads `meta/r4.txt`, which isn't part of the API. Software outside this repository can't: it needs its own list of R4's types.

From [rules.rs](../poc/anonymizer/src/rules.rs):

```rust
fn is_type(name: &str) -> bool {
    let types = include_str!("../../../meta/r4.txt").lines();
    // Then come the value sets.
    types.take_while(|line| !line.starts_with('(')).any(|line| {
        let mut words = line.split_whitespace();
        match line.starts_with(' ') {
            // `gender  0..1  code(administrative-gender)`
            true => words
                .skip(2)
                .any(|word| word.split('(').next() == Some(name)),
            // `HumanName  Element`
            false => words.next() == Some(name),
        }
    })
}
```

The table maker needs to know which types are primitive, as a column can't hold a HumanName, and how JSON writes each. So it lists them, in [cell.rs](../poc/table-maker/src/cell.rs):

```rust
const PRIMITIVES: [(&str, Kind); 20] = [
    ("boolean", Kind::Boolean),
    ("integer", Kind::Integer),
    ("positiveInt", Kind::Integer),
```

It also refuses `getReferenceKey('Pateint')`, which would find nothing. For that it asks for a path with the type, in [keys.rs](../poc/table-maker/src/keys.rs):

```rust
            && Path::new(&format!("ofType({name})")).is_err()
```

## A value from JSON text

```rust
patient.set("address[0]", Input::from_json(r#"{"city": "x"}"#)?)?;
```

**For** the `replaceWith` of the anonymizer's `substitute`.

**Without it,** the anonymizer turns a `serde_json::Value` into an `Input`. That loses the last zero of `75.50`, so a decimal needs quotes.

From [rules.rs](../poc/anonymizer/src/rules.rs):

```rust
pub(crate) fn input(json: &Value) -> Result<Input, String> {
    Ok(match json {
        Value::String(text) => text.as_str().into(),
        Value::Bool(value) => (*value).into(),
        Value::Array(items) => items
            .iter()
            .map(input)
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        Value::Object(fields) => {
            let mut object = Object::new();
            for (name, value) in fields {
                object = object.with(name, input(value)?);
            }
            object.into()
        }
        // `serde_json` turns 75.50 into 75.5.
        Value::Number(number) => match number.as_i64().map(i32::try_from) {
            Some(Ok(number)) => number.into(),
            _ => return Err(format!("replaceWith: write {number} in quotes")),
        },
        Value::Null => return Err("replaceWith can't have null".into()),
    })
}
```

## An element's name in JSON

```rust
element.json_name()   // valueQuantity, where name() is value[x]
```

**For** a rule of the anonymizer such as `Observation.valueQuantity`.

**Without it,** the anonymizer compares `value` and `type_name()`. To write the name, it needs `json_name` in `walk.rs`.

From [path.rs](../poc/anonymizer/src/path.rs):

```rust
fn is_named(element: &Element, name: &str) -> bool {
    let is_type = |rest: &str| rest.is_empty() || rest.eq_ignore_ascii_case(element.type_name());
    match element.name().strip_suffix("[x]") {
        Some(choice) => name.strip_prefix(choice).is_some_and(is_type),
        None => element.name() == name,
    }
}
```

## Where an error is in the text

```rust
error.line, error.column   // 3, 13 of "active": "yes"
```

**For** the validator to name the line of each issue, and its page to mark it. In a Bundle of a million lines, `Bundle.entry[812].resource.status` alone doesn't help much.

**Without it,** the validator reads the JSON text again for the paths it has. For malformed JSON, it takes the line from the end of the message, `expected ident at line 3 column 16`, which breaks if that text ever changes.
This search by path once gave the line of `statusHistory` for an error in `status`. It still gives the line of `valueString` for a wrong `valueAddress` before it, as the path of both is `value[x]`.
The errors of `validate` have the same need, and there the text is gone. So a resource would have to keep the place of each element, or the call takes the text: `error.place(json)`.

This is the core of it, from [place.rs](../poc/validator/src/place.rs):

```rust
fn find(value: &RawValue, depth: usize, json: &str, wanted: &mut [&mut Wanted]) {
    let place = value.get().as_ptr() as usize - json.as_ptr() as usize;
    for issue in wanted.iter_mut().filter(|issue| issue.depth <= depth) {
        (issue.depth, issue.place) = (depth, place);
    }
    let mut groups: HashMap<&str, Vec<&mut Wanted>> = HashMap::new();
    for issue in wanted.iter_mut() {
        if let Some(step) = issue.steps.get(depth) {
            groups.entry(step).or_default().push(issue);
        }
    }
    if groups.is_empty() {
        return;
    }
    if let Ok(items) = from_str::<Vec<&RawValue>>(value.get()) {
        for (step, mut group) in groups {
            let index = step.strip_suffix(']').and_then(|i| i.parse::<usize>().ok());
            if let Some(item) = index.and_then(|i| items.get(i)) {
                find(item, depth + 1, json, &mut group);
            }
        }
    } else if let Ok(fields) = from_str::<HashMap<String, &RawValue>>(value.get()) {
        for (step, mut group) in groups {
            // The metadata in `_birthDate` comes last: it has only what `birthDate` hasn't.
            let mut values: Vec<_> = fields
                .iter()
                .filter(|(key, _)| is_named(key, step))
                .collect();
            // Of two choices, the second is the error.
            values.sort_by_key(|(key, value)| (key.starts_with('_'), value.get().as_ptr()));
            for (key, value) in values {
                let mut group: Vec<_> = group.iter_mut().map(|issue| &mut **issue).collect();
                // The value itself is a better place than its metadata.
                if key.starts_with('_') && fields.contains_key(key.trim_start_matches('_')) {
                    group.retain(|issue| issue.steps.len() > depth + 1);
                }
                find(value, depth + 1, json, &mut group);
            }
        }
    }
}
```

## Which types a reference allows

```rust
observation.get("subject")?.allows("Medication")   // false: only Patient, Group, Device or Location
```

**For** the validator to follow `#m1` to a contained Medication, and report that it can't be a `subject`. `validate` follows nothing, but `r4.txt` has the answer.

**Without it,** the validator writes the type into a copy of the resource and validates that, once for each kind of reference. Editing the whole Bundle instead took over a minute for one of 57 MB, as each `set` takes longer the larger the resource is.

From [follow.rs](../poc/validator/src/follow.rs):

```rust
fn why_not(resource: &Resource, path: &str, actual: &str) -> Option<String> {
    let mut copy = resource.clone();
    copy.set(&format!("{path}.type"), actual).ok()?;
    let errors = copy.validate().err()?;
    let path = format!("{}.{path}", resource.resource_type());
    let is_same = |e: &Error| e.category == Category::InvalidReference && e.path == path;
    errors.into_iter().find(is_same).map(|error| error.message)
}
```

## Where R4 defines an element

```rust
element.definition()   // Patient.contact, or Questionnaire.item for an item in an item
```

**For** the rules of R4, which belong to such a name: `pat-1` to `Patient.contact`. `type_name()` is only `BackboneElement` there.

**Without it,** the validator puts the names around the element together, and has to know which definitions are used twice.
This guess missed `obs-3` in the components of an Observation, whose `referenceRange` R4 defines only at `Observation.referenceRange`.

From [tree.rs](../poc/validator/src/tree.rs):

```rust
fn defined_at(outer: &str, name: &str) -> String {
    let name = match (outer, name) {
        ("Observation.component", "referenceRange") => return "Observation.referenceRange".into(),
        ("Parameters.parameter" | "OperationDefinition.parameter", "part") => "parameter",
        ("ValueSet.compose", "exclude") => "include",
        ("Contract.term", "group") => "term",
        _ => name,
    };
    let mut names: Vec<_> = outer.split('.').collect();
    if let Some(same) = names.iter().skip(1).position(|n| *n == name) {
        names.truncate(same + 1);
    }
    names.push(name);
    names.join(".")
}
```

## Whether a Quantity is a SimpleQuantity

```rust
range.get("low")?.profile()   // SimpleQuantity, where type_name() is Quantity
```

**For** the rule `sqty-1`: `{"value": 5, "comparator": "<"}` is a valid `Observation.valueQuantity`, but not a valid `low` of a Range. `r4.txt` doesn't keep the difference.

**Without it,** the validator's `rules.cs` reads R4's definitions again, and writes the rule to `rules.txt` once for each of the 55 elements, such as `Range.low`. A choice such as `dose[x]` is there too, whatever type it holds: only a Quantity has a `comparator`.
It finds them by [where R4 defines an element](#where-r4-defines-an-element), so that guess has to be right for each. For a `Contract.term.group` it wasn't.

The rule itself, from [types.rs](../poc/validator/src/types.rs):

```rust
"sqty-1" => !n.has("comparator"),
```

## One type for resources and elements

```rust
fn has_name(node: &impl Read) -> bool { node.get("name").is_some() }   // A trait with get, all and children
```

**For** code that works on both: `Organization` and `Patient.contact` each have a rule that asks for a `name`. Both have the same methods, but no trait.

**Without it,** the validator wraps them in an enum. It also finds every element at a path, such as `contained.meta.versionId`, which `get` can't: a `get_all("name.given")` would save that too.

From [tree.rs](../poc/validator/src/tree.rs):

```rust
    pub fn all(self, path: &str) -> Vec<Node<'a>> {
        path.split('.').fold(vec![self], |nodes, name| {
            let inside = nodes.into_iter().flat_map(|node| match node {
                Node::Resource(r) => r.all(name).map(Node::new).collect::<Vec<_>>(),
                Node::Element(e) => e.all(name).map(Node::new).collect(),
            });
            inside.collect()
        })
    }
```

## Compare dates

```rust
start.partial_cmp(&end)   // None for 2012 and 2012-03, as it depends on the day
```

**For** `per-1`: a Period must not end before it starts. A pipeline that sorts Observations by date needs it too.

**Without it,** the validator computes the days and the zones itself. So does `fhirpath/src/date.rs`, which also has to read the date again: a constant such as `1978-03-12` is only text, and only an `Element` has `as_date_time()`.

From [dates.rs](../poc/validator/src/dates.rs):

```rust
pub fn compare(a: &Element, b: &Element) -> Option<Ordering> {
    let (a, b) = (a.as_date_time()?, b.as_date_time()?);
    if let (Some(at), Some(bt)) = (a.time, b.time) {
        return Some(moment(&a, &at)?.cmp(&moment(&b, &bt)?));
    }
    let parts = |d: &DateTime| [Some(d.year), d.month.map(u16::from), d.day.map(u16::from)];
    for pair in parts(&a).into_iter().zip(parts(&b)) {
        match pair {
            (Some(a), Some(b)) if a != b => return Some(a.cmp(&b)),
            (Some(_), Some(_)) => {}
            (None, None) => break,
            _ => return None,
        }
    }
    (a.time.is_none() && b.time.is_none()).then_some(Ordering::Equal)
}
```

## What a type is based on

```rust
Resource::is_a("DomainResource")   // false for a Bundle
```

**For** the rules that every resource of a kind has, such as `dom-6`. `r4.txt` has it: `Patient  DomainResource`.

**Without it,** the validator lists the three resources that aren't one. That is short, but only as R4 has so few.

From [rules.rs](../poc/validator/src/rules.rs):

```rust
        let base = match place.node {
            Node::Element(_) => "Element",
            Node::Resource(_) if ["Bundle", "Binary", "Parameters"].contains(&name) => "Resource",
            Node::Resource(_) => "DomainResource",
        };
```

## The questions of a resource

```rust
let questions: HashSet<Question> = resource.questions();
```

**For** asking a server in one batch, as the [spec](spec.md#terminology) recommends.

**Without it,** the validator calls `validate_with` with an answer it makes up, and throws the result away.

From [terminology.rs](../poc/validator/src/terminology.rs):

```rust
let _ = resource.validate_with(|question| {
    if !self.0.contains_key(question) && seen.insert(question.clone()) {
        questions.push(question.clone());
    }
    Answer::Valid
});
```

## Find an item by what is in it

```rust
parameters.find("parameter", "name", "result")   // As extension(url) does for extensions
```

**For** a `Parameters`, whose items are known only by their `name`. Codings by `system` and identifiers are alike.

**Without it,** the validator filters `all("parameter")` with this, from [terminology.rs](../poc/validator/src/terminology.rs):

```rust
fn is_named(parameter: &ironfly::Element, name: &str) -> bool {
    parameter.get("name").and_then(|n| n.text()).as_deref() == Some(name)
}
```

## Print an error

```rust
println!("{error}")   // INVALID_TYPE Patient.active: not a boolean
```

**For** every program with a command line. `Category` can be printed, but `Error` can't, and isn't a `std::error::Error`, so `?` doesn't work in a `main` that returns `Box<dyn Error>`.

**Without it,** the anonymizer, the validator, the table maker and `examples/parse.rs` each write the same line. From [lib.rs](../poc/anonymizer/src/lib.rs):

```rust
fn lines(errors: Vec<ironfly::Error>) -> String {
    let line = |e: &ironfly::Error| format!("{} {}: {}", e.category, e.path, e.message);
    errors.iter().map(line).collect::<Vec<_>>().join("\n")
}
```

## What a reference leads to

```rust
reference.target()                    // Some(("Patient", "23")) for http://x.org/fhir/Patient/23/_history/2
bundle.entry("urn:uuid:c757…")        // The resource with this fullUrl
```

**For** three programs: the anonymizer hashes only the id in a reference, the validator follows it to check its type, and the table maker joins tables by it.

**Without it,** each has a part of the rules of [R4](https://hl7.org/fhir/R4/references.html#literal). The anonymizer and the table maker both split the text, and don't agree on `http://x.org/fhir/Patient/23/Observation/5`: the anonymizer hashes all of it, as `23` would stay readable, and the table maker takes `5`.

From [keys.rs](../poc/table-maker/src/keys.rs):

```rust
fn split(text: &str) -> Option<(&str, &str)> {
    let is_id = |id: &str| {
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
        (1..=64).contains(&id.len()) && id.chars().all(is_allowed)
    };
    let (current, version) = text.split_once("/_history/").unwrap_or((text, "1"));
    let (start, id) = current.rsplit_once('/')?;
    let (is_base, name) = match start.rsplit_once('/') {
        None => (true, start),
        Some((base, name)) => {
            let is_url = base.starts_with("http://") || base.starts_with("https://");
            (is_url && !base.ends_with('/'), name)
        }
    };
    // `http://x.org/Patient?identifier=http://x.org/Patient/5` is a search.
    let is_split = is_base && !start.contains(['?', '#']) && is_id(id) && is_id(version);
    (is_split && Resource::new(name).is_ok()).then_some((name, id))
}
```

The validator and the table maker both list the entries of a Bundle by their `fullUrl`. From [keys.rs](../poc/table-maker/src/keys.rs):

```rust
fn entries(bundle: &Resource) -> Entries {
    let mut entries = Entries::new();
    for entry in bundle.all("entry") {
        let url = entry.get("fullUrl").and_then(Element::text);
        let resource = entry.get("resource").and_then(Element::resource);
        let Some((url, resource)) = url.zip(resource) else {
            continue;
        };
        let id = resource.get("id").and_then(Element::text);
        let new = (resource.resource_type().into(), id.map(String::from));
        let known = entries.entry(url.into()).or_insert_with(|| new.clone());
        // It could be either.
        if *known != new {
            known.1 = None;
        }
    }
    entries
}
```

## Read JSON that isn't a resource

```rust
ironfly::check_json(text)?   // Err: malformed, two equal keys, or nested too deep
```

**For** the settings of a program, such as a view or the anonymizer's rules. `serde_json` silently takes the last of two equal keys, which could be another rule than the person meant.
A ViewDefinition is even a FHIR resource, but not one of R4. So the best would be `parse` with definitions that a program adds, in the format of `r4.txt`.

**Without it,** both let `parse` read it as a resource and ignore that it isn't one. From [view.rs](../poc/table-maker/src/view.rs):

```rust
        let is_other = |c| matches!(c, Category::MissingResourceType | Category::UnknownResource);
        if let Err(errors) = ironfly::parse(json)
            && !errors.iter().any(|e| is_other(e.category))
        {
            return Err(lines(errors));
        }
```

## The type of an item

```rust
item.type_name()   // HumanName, boolean, Patient
```

**For** programs that show or check what a path found: the table maker refuses a HumanName in a column, and text in one of integers.

**Without it,** it has to list every kind of `Item`, though `ironfly-fhirpath` has this function inside. As `Item` may get new kinds, the last line is a guess. From [cell.rs](../poc/table-maker/src/cell.rs):

```rust
pub fn type_name<'i>(item: &'i Item) -> &'i str {
    match item {
        Item::Resource(resource) => resource.resource_type(),
        Item::Element(element) => element.type_name(),
        Item::Boolean(_) => "boolean",
        Item::Integer(_) => "integer",
        Item::String(_) => "string",
        Item::Decimal(_) => "decimal",
        Item::Date(_) => "date",
        Item::DateTime(_) => "dateTime",
        Item::Time(_) => "time",
        _ => "unknown",
    }
}
```

## The type that a path finds

```rust
path.types("Patient")   // birthDate: ["date"], multipleBirth: ["boolean", "integer"]
```

**For** the table maker to refuse a column of two types when it reads the view. `new_with` already follows the path through R4 to refuse `nmae`, so it knows the types.

**Without it,** the table maker compares the values, so whether a view works depends on the resources. From [rows.rs](../poc/table-maker/src/rows.rs):

```rust
            for found in cell.types() {
                let first = known.get_or_insert(found);
                if first.0 != found.0 {
                    let why = format!("has values of two types, {} and {}", first.0, found.0);
                    return Err(format!("{}: {why}", column.name));
                }
            }
```

## A constant from JSON

```rust
let born: Item<'static> = Item::from_json("date", "\"1978-03-12\"")?;   // Err: "yesterday" isn't a date
```

**For** the constants of a view, such as `"valueDate": "1978-03-12"`. `Item::Date("yesterday".into())` is accepted, and only an error where a path uses it.

**Without it,** the table maker puts the constant into a Parameters resource, as its `parameter` also has a `name` and a `value[x]`, and lets `parse` check it. As an element of that resource can't be a constant, it then makes an `Item` for each type. `ironfly-fhirpath` has such a list inside, for `birthDate.value`.

From [view.rs](../poc/table-maker/src/view.rs):

```rust
        let value = match (element.type_name(), element.as_i32()) {
            ("boolean", _) => Item::Boolean(text == "true"),
            ("date", _) => Item::Date(text),
            ("dateTime" | "instant", _) => Item::DateTime(text),
            ("time", _) => Item::Time(text),
            (_, Some(number)) => Item::Integer(number),
            ("decimal", _) => Item::Decimal(text),
            _ => Item::String(text),
        };
```
