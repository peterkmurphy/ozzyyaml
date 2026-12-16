//! `Rc`-identity bookkeeping: which nodes get anchors and which are aliases.

use ozzyyaml::Value;
use std::collections::HashMap;
use std::rc::Rc;

type Ident = *const Value;

/// What to write for one visit of a node.
pub(crate) enum Visit {
    /// Write the node normally.
    Plain,
    /// Write the node with this anchor name.
    Anchor(String),
    /// Write an alias to this already-anchored node.
    Alias(String),
}

/// How generated anchor names are spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnchorNameStyle {
    /// `a`, `b`, … `z`, `aa`, … (flow/block default).
    Letters,
    /// `id001`, `id002`, … (PyYAML-compatible canonical; IDs assigned on the
    /// second depth-first pre-pass visit, matching PyYAML's Serializer).
    IdNumeric,
}

/// Identity tables for one emission run.
pub(crate) struct Anchors {
    counts: HashMap<Ident, usize>,
    names: HashMap<Ident, String>,
    /// Nodes already emitted (for alias vs first definition).
    seen_emit: HashMap<Ident, ()>,
    next: usize,
    name_style: AnchorNameStyle,
}

impl Anchors {
    /// Count how often each node (by address) is reachable from `root`.
    pub(crate) fn scan(root: &Value) -> Self {
        Self::scan_with_names(root, AnchorNameStyle::Letters)
    }

    pub(crate) fn scan_with_names(root: &Value, name_style: AnchorNameStyle) -> Self {
        let mut counts = HashMap::new();
        count(root, &mut counts);
        let mut names = HashMap::new();
        let mut next = 0;
        // PyYAML Serializer.anchor_node assigns `idNNN` on the *second*
        // depth-first encounter (key then value per mapping pair). Match that
        // order for canonical dumps so alias numbers line up.
        if name_style == AnchorNameStyle::IdNumeric {
            assign_ids_pyyaml(root, &mut names, &mut next);
        }
        Self {
            counts,
            names,
            seen_emit: HashMap::new(),
            next,
            name_style,
        }
    }

    /// Decide how to write `value`; assigns an anchor name on first sight of
    /// any node reachable more than once, before its children are visited so
    /// that cycles resolve to aliases.
    pub(crate) fn visit(&mut self, value: &Value) -> Visit {
        let id: Ident = value;
        match self.name_style {
            AnchorNameStyle::IdNumeric => {
                if let Some(name) = self.names.get(&id) {
                    if self.seen_emit.contains_key(&id) {
                        return Visit::Alias(name.clone());
                    }
                    self.seen_emit.insert(id, ());
                    return Visit::Anchor(name.clone());
                }
                Visit::Plain
            }
            AnchorNameStyle::Letters => {
                if let Some(name) = self.names.get(&id) {
                    return Visit::Alias(name.clone());
                }
                if self.counts.get(&id).copied().unwrap_or(0) > 1 {
                    let name = generated_name(self.next);
                    self.next += 1;
                    self.names.insert(id, name.clone());
                    return Visit::Anchor(name);
                }
                Visit::Plain
            }
        }
    }
}

/// Mirror PyYAML's `Serializer.anchor_node`: first encounter records `None`,
/// second encounter assigns the next `idNNN`. Children are walked only on the
/// first encounter (key then value for each mapping pair).
fn assign_ids_pyyaml(root: &Value, names: &mut HashMap<Ident, String>, next: &mut usize) {
    // None = seen once (pending); Some(name) = assigned on second visit.
    let mut pending: HashMap<Ident, Option<String>> = HashMap::new();
    anchor_node(root, &mut pending, names, next);
}

fn anchor_node(
    value: &Value,
    pending: &mut HashMap<Ident, Option<String>>,
    names: &mut HashMap<Ident, String>,
    next: &mut usize,
) {
    let id: Ident = value;
    if let Some(slot) = pending.get_mut(&id) {
        if slot.is_none() {
            *next += 1;
            let name = format!("id{:03}", *next);
            *slot = Some(name.clone());
            names.insert(id, name);
        }
        return;
    }
    pending.insert(id, None);
    match value {
        Value::Sequence(items) => {
            for item in items.borrow().iter() {
                anchor_node(item, pending, names, next);
            }
        }
        Value::Mapping(entries) => {
            for (k, v) in entries.borrow().iter() {
                anchor_node(k, pending, names, next);
                anchor_node(v, pending, names, next);
            }
        }
        _ => {}
    }
}

fn count(root: &Value, counts: &mut HashMap<Ident, usize>) {
    let mut stack: Vec<Rc<Value>> = Vec::new();
    bump_and_push_children(root, counts, &mut stack);
    while let Some(node) = stack.pop() {
        bump_and_push_children(&node, counts, &mut stack);
    }
}

fn bump_and_push_children(
    value: &Value,
    counts: &mut HashMap<Ident, usize>,
    stack: &mut Vec<Rc<Value>>,
) {
    let seen = counts.entry(value).or_insert(0);
    *seen += 1;
    if *seen > 1 {
        return;
    }
    match value {
        Value::Sequence(items) => {
            for item in items.borrow().iter().rev() {
                stack.push(Rc::clone(item));
            }
        }
        Value::Mapping(entries) => {
            for (k, v) in entries.borrow().iter().rev() {
                stack.push(Rc::clone(v));
                stack.push(Rc::clone(k));
            }
        }
        _ => {}
    }
}

/// `a`, `b`, … `z`, `aa`, `ab`, … (bijective base 26).
fn generated_name(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'a' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).expect("ascii")
}

#[cfg(test)]
mod tests {
    use super::generated_name;

    #[test]
    fn generated_names_are_bijective_base_26() {
        assert_eq!(generated_name(0), "a");
        assert_eq!(generated_name(25), "z");
        assert_eq!(generated_name(26), "aa");
        assert_eq!(generated_name(27), "ab");
        assert_eq!(generated_name(26 + 26 * 26), "aaa");
    }
}
