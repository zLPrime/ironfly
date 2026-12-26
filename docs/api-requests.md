# API requests

What programs built on Ironfly miss in its [API](spec.md#reading). They come from the [proofs of concept](plan.md#phase-7-proofs-of-concept), which never change the API themselves.
None is agreed on.

Add one even if there is a way around it: the call that is missing, what it is for, and how the program manages without it.
Copy that code here and link to its file, on the line before. `cargo test` fails once the two differ, so copy it again after a change.
When one is accepted, it becomes a stage in the plan. When one is refused, [Decisions](plan.md#decisions) says why. Then delete its section.

| Request | For | Without it |
|---|---|---|
| [Remove a value, but not its metadata](#remove-a-value-but-not-its-metadata) | Anonymizer | Left out |
| [Every element with its path](#every-element-with-its-path) | Anonymizer | A walk of its own, and slower |
| [Whether R4 has a type](#whether-r4-has-a-type) | Anonymizer | Reads a file that only this repository has |
| [A value from JSON text](#a-value-from-json-text) | Anonymizer | A conversion of its own, and a decimal needs quotes |
| [An element's name in JSON](#an-elements-name-in-json) | Anonymizer | Compares name and type |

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
