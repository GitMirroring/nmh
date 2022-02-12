use super::*;

#[test]
fn embedded_quote() {
    let unquoted = r#"a "b" c"#;
    let quoted = r#""a \"b\" c""#;
    assert_eq!(quoted, quote(unquoted));
}
