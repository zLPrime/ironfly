//! Replaces an element with a new value, except for what an earlier rule decided inside it.

use crate::node::Node;

/// Then everything inside it is decided.
pub fn substitute(old: &mut Node, new: &Node) {
    replace(old, Some(new));
    old.decide();
}

/// Without a `new` value, only what was decided stays.
fn replace(old: &mut Node, new: Option<&Node>) {
    let new_items = |name: &str| {
        let items = new.into_iter().flat_map(|n| &n.children);
        items.filter(|c| c.name == name).collect::<Vec<_>>()
    };
    let mut kept: Vec<Node> = Vec::new();
    for mut child in std::mem::take(&mut old.children) {
        // The second old `given` becomes the second new one.
        let index = kept.iter().filter(|c| c.name == child.name).count();
        match new_items(&child.name).get(index) {
            _ if child.is_decided => {}
            Some(new) => replace(&mut child, Some(new)),
            None if has_decided(&child) => replace(&mut child, None),
            None => continue,
        }
        kept.push(child);
    }
    let mut names: Vec<&str> = new
        .iter()
        .flat_map(|n| &n.children)
        .map(|c| &*c.name)
        .collect();
    names.dedup();
    for name in names {
        let count = kept.iter().filter(|c| c.name == name).count();
        kept.extend(new_items(name).into_iter().skip(count).cloned());
    }
    old.children = kept;
    old.value = new.and_then(|n| n.value.clone());
}

fn has_decided(node: &Node) -> bool {
    node.children.iter().any(|c| c.is_decided || has_decided(c))
}
