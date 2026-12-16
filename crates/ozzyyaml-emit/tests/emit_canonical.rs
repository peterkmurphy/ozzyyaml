use ozzyyaml::Value;
use ozzyyaml_emit::{to_string_with_options, EmitOptions, EmitStyle};

#[test]
fn canonical_tags_scalars_and_opens_with_document_start() {
    let v = Value::Mapping(std::cell::RefCell::new(vec![(
        std::rc::Rc::new(Value::String("a".into())),
        std::rc::Rc::new(Value::Int(1)),
    )]));
    let text = to_string_with_options(
        &v,
        &EmitOptions {
            style: EmitStyle::Canonical,
        },
    )
    .unwrap();
    assert!(text.starts_with("---\n"));
    assert!(text.contains("!!map"));
    assert!(text.contains("!!str \"a\""));
    assert!(text.contains("!!int \"1\""));
    assert!(text.contains('?'));
}
