use ozzyyaml::Value;
use ozzyyaml_emit::{to_string_with_options, EmitOptions, EmitStyle};

fn canonical(v: &Value) -> String {
    to_string_with_options(
        v,
        &EmitOptions {
            style: EmitStyle::Canonical,
        },
    )
    .unwrap()
}

#[test]
fn canonical_tags_scalars_and_opens_with_document_start() {
    let v = Value::Mapping(std::cell::RefCell::new(vec![(
        std::rc::Rc::new(Value::String("a".into())),
        std::rc::Rc::new(Value::Int(1)),
    )]));
    let text = canonical(&v);
    assert!(text.starts_with("---\n"));
    assert!(text.contains("!!map"));
    assert!(text.contains("!!str \"a\""));
    assert!(text.contains("!!int \"1\""));
    assert!(text.contains('?'));
}

#[test]
fn canonical_null_is_empty_quoted_content() {
    assert_eq!(canonical(&Value::Null), "---\n!!null \"\"\n");
}

#[test]
fn canonical_bool_normalized_spellings() {
    assert_eq!(canonical(&Value::Bool(true)), "---\n!!bool \"true\"\n");
    assert_eq!(canonical(&Value::Bool(false)), "---\n!!bool \"false\"\n");
}

#[test]
fn canonical_int_is_plain_decimal() {
    // Hex/octal forms are normalized at Core compose into Value::Int; emit
    // always prints the decimal content string.
    assert_eq!(canonical(&Value::Int(23)), "---\n!!int \"23\"\n");
    assert_eq!(canonical(&Value::Int(1000)), "---\n!!int \"1000\"\n");
}

#[test]
fn canonical_float_pyyaml_spellings() {
    assert_eq!(canonical(&Value::Float(1.0)), "---\n!!float \"1.0\"\n");
    assert_eq!(
        canonical(&Value::Float(f64::INFINITY)),
        "---\n!!float \".inf\"\n"
    );
    assert_eq!(
        canonical(&Value::Float(f64::NEG_INFINITY)),
        "---\n!!float \"-.inf\"\n"
    );
    let nan = canonical(&Value::Float(f64::NAN));
    assert_eq!(nan, "---\n!!float \".nan\"\n");
}
