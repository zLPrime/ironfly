//! Reads resources and elements the same way, and visits all of them, also in nested resources.

use crate::walk::walk;
use ironfly::{Element, Resource};
use std::{borrow::Cow, collections::HashMap, rc::Rc};

/// A resource or an element, as Ironfly has no common type for them: see `docs/api-requests.md`.
#[derive(Clone, Copy)]
pub enum Node<'a> {
    Resource(&'a Resource),
    Element(&'a Element),
}

impl<'a> Node<'a> {
    fn new(element: &'a Element) -> Node<'a> {
        element
            .resource()
            .map_or(Node::Element(element), Node::Resource)
    }

    pub fn type_name(self) -> &'a str {
        match self {
            Node::Resource(resource) => resource.resource_type(),
            Node::Element(element) => element.type_name(),
        }
    }

    /// Every element at this path, such as `coding.code`, in every item.
    pub fn all(self, path: &str) -> Vec<Node<'a>> {
        path.split('.').fold(vec![self], |nodes, name| {
            let inside = nodes.into_iter().flat_map(|node| match node {
                Node::Resource(r) => r.all(name).map(Node::new).collect::<Vec<_>>(),
                Node::Element(e) => e.all(name).map(Node::new).collect(),
            });
            inside.collect()
        })
    }

    pub fn has(self, path: &str) -> bool {
        !self.all(path).is_empty()
    }

    /// How many of these elements it has.
    pub fn count(self, names: &[&str]) -> usize {
        names.iter().map(|name| self.all(name).len()).sum()
    }

    pub fn has_any(self, names: &[&str]) -> bool {
        self.count(names) > 0
    }

    pub fn element(self, path: &str) -> Option<&'a Element> {
        match self.all(path).first() {
            Some(Node::Element(element)) => Some(element),
            _ => None,
        }
    }

    /// Its own value. Empty without one, which no value in FHIR is.
    pub fn value(self) -> Cow<'a, str> {
        match self {
            Node::Element(element) => element.text().unwrap_or_default(),
            Node::Resource(_) => "".into(),
        }
    }

    /// The value of the first element at this path.
    pub fn text(self, path: &str) -> Cow<'a, str> {
        self.element(path)
            .and_then(Element::text)
            .unwrap_or_default()
    }

    /// Whether the value there is one of these.
    pub fn is(self, path: &str, values: &[&str]) -> bool {
        values.contains(&&*self.text(path))
    }

    /// Whether a CodeableConcept there has this code.
    pub fn has_code(self, path: &str, system: &str, code: &str) -> bool {
        let codings = self.all(&format!("{path}.coding"));
        codings
            .iter()
            .any(|c| c.is("system", &[system]) && c.is("code", &[code]))
    }

    /// What is right inside, with the name of each. A nested resource has the name of its element.
    pub fn children(self) -> Vec<(&'a str, Node<'a>)> {
        let named = |element: &'a Element| (element.name(), Node::new(element));
        match self {
            Node::Resource(resource) => resource.children().map(named).collect(),
            Node::Element(element) => element.children().map(named).collect(),
        }
    }

    /// Everything inside, at any depth.
    pub fn descendants(self) -> Vec<(&'a str, Node<'a>)> {
        let inside = self.children().into_iter().flat_map(|child| {
            let deeper = child.1.descendants();
            [child].into_iter().chain(deeper)
        });
        inside.collect()
    }
}

/// Where a node is.
#[derive(Clone)]
pub struct Place<'a> {
    /// From the outermost resource, such as `Patient.contact[0]`.
    pub path: String,
    /// The same from `resource`, as `Resource::set` takes it: `contact[0]`. Empty for a resource.
    pub inner: String,
    /// Where R4 defines it, such as `Patient.contact`, or `HumanName.given` in any name.
    pub context: String,
    pub node: Node<'a>,
    /// The resource it is in. For a resource, itself.
    pub resource: &'a Resource,
    /// The same, except in a contained resource, where it is the one that contains it.
    pub root: &'a Resource,
    /// What `root` contains, by id.
    pub contained: Rc<Contained<'a>>,
}

type Contained<'a> = HashMap<Cow<'a, str>, &'a Resource>;

/// Shows every resource and element to `see`, in the order of the JSON.
pub fn visit<'a>(resource: &'a Resource, see: &mut impl FnMut(&Place<'a>)) {
    let (path, contained) = (resource.resource_type(), contained(resource));
    inside(resource, resource, &contained, path, see);
}

fn contained(root: &Resource) -> Rc<Contained<'_>> {
    let mut found = HashMap::new();
    for resource in root.all("contained").filter_map(Element::resource) {
        if let Some(id) = resource.get("id").and_then(Element::text) {
            found.entry(id).or_insert(resource);
        }
    }
    found.into()
}

fn inside<'a>(
    resource: &'a Resource,
    root: &'a Resource,
    ids: &Rc<Contained<'a>>,
    path: &str,
    see: &mut impl FnMut(&Place<'a>),
) {
    let name = resource.resource_type();
    let (inner, context) = (String::new(), name.into());
    let node = Node::Resource(resource);
    see(&Place {
        path: path.into(),
        inner,
        context,
        node,
        resource,
        root,
        contained: ids.clone(),
    });
    // The elements around the next one: the path of each, and the context of what is inside.
    let mut around: Vec<(String, String)> = Vec::new();
    for (inner, element) in walk(resource) {
        let after = |outer: &str| inner.strip_prefix(outer);
        let is_around = |outer: &str| after(outer).is_some_and(|rest| rest.starts_with('.'));
        while around.pop_if(|(outer, _)| !is_around(outer)).is_some() {}
        let outer = around.last().map_or(name, |(_, context)| context);
        let context = defined_at(outer, element.name());
        // Only the types that are named have a definition of their own.
        let is_named = !["BackboneElement", "Element"].contains(&element.type_name());
        let inside_it = if is_named {
            element.type_name()
        } else {
            &context
        };
        around.push((inner.clone(), inside_it.into()));
        let path = format!("{path}.{inner}");
        match element.resource() {
            Some(nested) if element.name() == "contained" => inside(nested, root, ids, &path, see),
            Some(nested) => inside(nested, nested, &contained(nested), &path, see),
            None => {
                let node = Node::Element(element);
                see(&Place {
                    path,
                    inner,
                    context,
                    node,
                    resource,
                    root,
                    contained: ids.clone(),
                });
            }
        }
    }
}

/// `Questionnaire.item` for an `item` in a `Questionnaire.item`, as R4 defines it only once.
/// Ironfly knows this name, but doesn't tell: see `docs/api-requests.md`.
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
