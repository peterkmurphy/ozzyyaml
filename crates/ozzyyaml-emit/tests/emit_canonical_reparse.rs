//! Canonical emit reparse invariant (workorder prerequisite).
//!
//! For every valid yaml-test-suite case: compose → EmitStyle::Canonical →
//! recompose, and assert Value equality (acyclic). Canonical output must
//! always reparse without error.

use ozzyyaml::{load_all, Value};
use ozzyyaml_emit::{dump_all_with_options, EmitOptions, EmitStyle};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn suite_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/yaml-test-suite")
}

fn valid_suite_ids(root: &Path) -> Vec<String> {
    let mut ids: Vec<_> = std::fs::read_dir(root)
        .expect("suite root")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let d = e.path();
            d.join("in.yaml").is_file()
                && d.join("test.event").is_file()
                && !d.join("error").exists()
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    ids
}

fn is_cyclic(v: &Value) -> bool {
    fn walk(node: &Rc<Value>, stack: &mut HashSet<*const Value>) -> bool {
        let ptr = Rc::as_ptr(node);
        if !stack.insert(ptr) {
            return true;
        }
        let cyclic = match node.as_ref() {
            Value::Sequence(items) => items.borrow().iter().any(|c| walk(c, stack)),
            Value::Mapping(entries) => entries
                .borrow()
                .iter()
                .any(|(k, val)| walk(k, stack) || walk(val, stack)),
            _ => false,
        };
        stack.remove(&ptr);
        cyclic
    }
    let mut stack = HashSet::new();
    match v {
        Value::Sequence(items) => items.borrow().iter().any(|c| walk(c, &mut stack)),
        Value::Mapping(entries) => entries
            .borrow()
            .iter()
            .any(|(k, val)| walk(k, &mut stack) || walk(val, &mut stack)),
        _ => false,
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x.to_bits() == y.to_bits(),
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Sequence(x), Value::Sequence(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.len() == yb.len() && xb.iter().zip(yb.iter()).all(|(a, b)| values_equal(a, b))
        }
        (Value::Mapping(x), Value::Mapping(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.len() == yb.len()
                && xb
                    .iter()
                    .zip(yb.iter())
                    .all(|((ak, av), (bk, bv))| values_equal(ak, bk) && values_equal(av, bv))
        }
        _ => false,
    }
}

const CANONICAL: EmitOptions = EmitOptions {
    style: EmitStyle::Canonical,
};

#[test]
fn suite_canonical_reparse_invariant() {
    let root = suite_root();
    assert!(
        root.join("229Q").is_dir(),
        "yaml-test-suite submodule missing; run `git submodule update --init`"
    );
    let ids = valid_suite_ids(&root);
    assert_eq!(
        ids.len(),
        255,
        "expected 255 valid suite cases, got {}",
        ids.len()
    );

    let mut compared = 0usize;
    let mut skipped_cycles = 0usize;
    let mut failures = Vec::new();

    for id in &ids {
        let yaml = match std::fs::read_to_string(root.join(id).join("in.yaml")) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("{id}: read {e}"));
                continue;
            }
        };
        let docs = match load_all(&yaml) {
            Ok(d) => d,
            Err(e) => {
                failures.push(format!("{id}: compose {e}"));
                continue;
            }
        };
        let emitted = match dump_all_with_options(&docs, &CANONICAL) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("{id}: canonical emit {e}"));
                continue;
            }
        };
        let back = match load_all(&emitted) {
            Ok(d) => d,
            Err(e) => {
                failures.push(format!("{id}: canonical reparse {e}; yaml={emitted:?}"));
                continue;
            }
        };
        if docs.iter().any(is_cyclic) {
            skipped_cycles += 1;
            continue;
        }
        if docs.len() != back.len()
            || docs
                .iter()
                .zip(back.iter())
                .any(|(a, b)| !values_equal(a, b))
        {
            failures.push(format!(
                "{id}: value mismatch after canonical; emitted={emitted:?}"
            ));
            continue;
        }
        compared += 1;
    }

    assert!(
        failures.is_empty(),
        "canonical reparse failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        compared + skipped_cycles == 255,
        "expected to process all 255 cases; compared={compared} skipped_cycles={skipped_cycles}"
    );
}

#[test]
fn canonical_reparse_adversarial_inputs() {
    let cases: &[(&str, &str)] = &[
        ("complex-map-key", "? {a: b}\n: ok\n"),
        ("complex-seq-key", "? [a, b]\n: ok\n"),
        ("alias-share", "[&a hello, *a]\n"),
        ("cycle-seq", "&a [*a]\n"),
        ("empty-map", "{}\n"),
        ("empty-seq", "[]\n"),
        ("multi-doc", "1\n---\n2\n"),
        ("non-ascii", "汉: 😀\n"),
        ("empty-stream", ""),
    ];
    for (name, yaml) in cases {
        let docs = load_all(yaml).unwrap_or_else(|e| panic!("{name}: compose {e}"));
        let emitted =
            dump_all_with_options(&docs, &CANONICAL).unwrap_or_else(|e| panic!("{name}: emit {e}"));
        let back =
            load_all(&emitted).unwrap_or_else(|e| panic!("{name}: reparse {e}; yaml={emitted:?}"));
        if docs.iter().any(is_cyclic) {
            continue;
        }
        assert_eq!(docs.len(), back.len(), "{name}: doc count");
        assert!(
            docs.iter()
                .zip(back.iter())
                .all(|(a, b)| values_equal(a, b)),
            "{name}: value mismatch; emitted={emitted:?}"
        );
    }
}
