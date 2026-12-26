//! Reads a parsed resource without copying it. A missing element, or a value of another type, gives `None`.

use crate::{
    Resource, meta,
    model::{Element, Value},
    primitive::{self, DateTime, Time},
};
use std::{borrow::Cow, collections::HashSet, sync::LazyLock};

impl Resource {
    /// Such as `Patient`.
    pub fn resource_type(&self) -> &str {
        self.type_name
    }

    /// The first item of an element, named as defined, such as `value[x]`, or as in JSON, such as `valueQuantity`.
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.all(name).next()
    }

    /// Every item of an element, in order.
    pub fn all(&self, name: &str) -> impl Iterator<Item = &Element> {
        named(&self.elements, name)
    }

    /// The first extension with exactly this `url`.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Patient","extension":[{"url":"http://example.org/pet","valueString":"cat"}]}"#;
    /// let patient = ironfly::parse(json).unwrap();
    /// let pet = patient.extension("http://example.org/pet").unwrap();
    /// assert_eq!(pet.get("value[x]").unwrap().text().unwrap(), "cat");
    /// ```
    pub fn extension(&self, url: &str) -> Option<&Element> {
        self.extensions(url).next()
    }

    /// Every extension with exactly this `url`, in order.
    pub fn extensions(&self, url: &str) -> impl Iterator<Item = &Element> {
        with_url(&self.elements, url)
    }

    /// Every element, in order.
    pub fn children(&self) -> impl Iterator<Item = &Element> {
        self.elements.iter()
    }

    /// Every element, also inside others, with its path as [`Resource::set`] takes it. A nested resource has its own `walk`.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Patient","name":[{"given":["Peter","James"]}]}"#;
    /// let patient = ironfly::parse(json).unwrap();
    /// let paths: Vec<_> = patient.walk().into_iter().map(|(path, _)| path).collect();
    /// assert_eq!(paths, ["name[0]", "name[0].given[0]", "name[0].given[1]"]);
    /// ```
    pub fn walk(&self) -> Vec<(String, &Element)> {
        let mut found = Vec::new();
        walk(&self.elements, "", &mut found);
        found
    }
}

fn walk<'a>(elements: &'a [Element], start: &str, found: &mut Vec<(String, &'a Element)>) {
    for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
        for (i, element) in items.iter().enumerate() {
            let mut path = format!("{start}{}", element.definition.name);
            if element.definition.repeats {
                path.push_str(&format!("[{i}]"));
            }
            let inner = format!("{path}.");
            found.push((path, element));
            walk(element.elements(), &inner, found);
        }
    }
}

impl Element {
    /// As defined, such as `given` or `value[x]`.
    pub fn name(&self) -> &str {
        self.definition.name
    }

    /// Such as `decimal` or `Quantity`. For a choice, the type it took. For a nested resource, its own type.
    pub fn type_name(&self) -> &str {
        self.type_name
    }

    /// Whether an element can have this [`type_name`](Element::type_name): `date`, but not `Date`.
    pub fn is_type_name(name: &str) -> bool {
        static NAMES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
            let types = meta::load();
            // `r4.txt` only names primitive types where an element has one.
            let named = types
                .values()
                .flat_map(|t| &t.elements)
                .map(|d| d.type_name);
            let primitive = named.filter(|name| name.starts_with(char::is_lowercase));
            let listed = types.values().filter(|t| !t.is_abstract);
            primitive.chain(listed.map(|t| t.shown_name)).collect()
        });
        NAMES.contains(name)
    }

    /// A primitive's value: `75.50`, `true`, `1974-12`, or a string without JSON escapes.
    /// `None` for an item with only metadata, such as a `null` in `given` filled by `_given`.
    pub fn text(&self) -> Option<Cow<'_, str>> {
        let Some(Value::Primitive(json)) = &self.value else {
            return None;
        };
        match json.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            Some(text) if !text.contains('\\') => Some(Cow::Borrowed(text)),
            Some(_) => serde_json::from_str(json).ok().map(Cow::Owned),
            None => Some(Cow::Borrowed(json)),
        }
    }

    /// A `boolean`.
    pub fn as_bool(&self) -> Option<bool> {
        self.json(&["boolean"])?.parse().ok()
    }

    /// An `integer`, `positiveInt` or `unsignedInt`.
    pub fn as_i32(&self) -> Option<i32> {
        self.json(&INTEGERS)?.parse().ok()
    }

    /// A `decimal` or one of the integer types. `None` if too large for an `f64`.
    pub fn as_f64(&self) -> Option<f64> {
        let types = ["decimal", "integer", "positiveInt", "unsignedInt"];
        let number: f64 = self.json(&types)?.parse().ok()?;
        number.is_finite().then_some(number)
    }

    /// A `date`, `dateTime` or `instant`.
    pub fn as_date_time(&self) -> Option<DateTime<'_>> {
        let json = self.json(&["date", "dateTime", "instant"])?;
        let text = json.strip_prefix('"')?.strip_suffix('"')?;
        primitive::date_time(self.type_name, text)
    }

    /// A `time`.
    pub fn as_time(&self) -> Option<Time<'_>> {
        let json = self.json(&["time"])?;
        primitive::time(json.strip_prefix('"')?.strip_suffix('"')?)
    }

    /// A resource inside another, as in `contained` or `Bundle.entry.resource`.
    pub fn resource(&self) -> Option<&Resource> {
        match &self.value {
            Some(Value::Resource(resource)) => Some(resource),
            _ => None,
        }
    }

    /// Like [`Resource::get`].
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.all(name).next()
    }

    /// Like [`Resource::all`].
    pub fn all(&self, name: &str) -> impl Iterator<Item = &Element> {
        named(self.elements(), name)
    }

    /// Like [`Resource::extension`].
    pub fn extension(&self, url: &str) -> Option<&Element> {
        self.extensions(url).next()
    }

    /// Like [`Resource::extensions`].
    pub fn extensions(&self, url: &str) -> impl Iterator<Item = &Element> {
        with_url(self.elements(), url)
    }

    /// Every element inside, in order. A primitive's are its metadata, such as from `_birthDate`.
    pub fn children(&self) -> impl Iterator<Item = &Element> {
        self.elements().iter()
    }

    /// The JSON text of a primitive of one of these types.
    fn json(&self, types: &[&str]) -> Option<&str> {
        match &self.value {
            Some(Value::Primitive(json)) if types.contains(&self.type_name) => Some(json),
            _ => None,
        }
    }

    fn elements(&self) -> &[Element] {
        match (&self.value, &self.metadata) {
            (Some(Value::Complex(elements)), _) | (_, Some(Value::Complex(elements))) => elements,
            _ => &[],
        }
    }
}

const INTEGERS: [&str; 3] = ["integer", "positiveInt", "unsignedInt"];

fn named<'a>(elements: &'a [Element], name: &str) -> impl Iterator<Item = &'a Element> {
    let is_named = move |e: &&Element| e.definition.name == name || e.definition.json_name == name;
    elements.iter().filter(is_named)
}

fn with_url<'a>(elements: &'a [Element], url: &str) -> impl Iterator<Item = &'a Element> {
    let has_url = move |e: &&Element| {
        e.get("url")
            .and_then(|u| u.text())
            .is_some_and(|u| u == url)
    };
    named(elements, "extension").filter(has_url)
}
