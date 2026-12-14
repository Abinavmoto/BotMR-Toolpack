use toolpack::input::parse_json;

#[test]
fn rejects_duplicate_keys_at_any_depth() {
    for text in [
        r#"{"x":1,"x":2}"#,
        r#"{"items":[{"x":1,"x":2}]}"#,
        r#"{"x":1,"\u0078":2}"#,
    ] {
        assert!(parse_json(text).unwrap_err().contains("duplicate"));
    }
}

#[test]
fn preserves_large_integer_and_decimal_spellings() {
    let raw =
        r#"{"id":184467440737095516170123,"price":0.12345678901234567890123456789,"limit":1e500}"#;
    let value = parse_json(raw).unwrap();
    let compact = serde_json::to_string(&value).unwrap();
    assert!(compact.contains("184467440737095516170123"));
    assert!(compact.contains("0.12345678901234567890123456789"));
    assert_eq!(parse_json(&compact).unwrap(), value);
}

#[test]
fn null_is_a_value_not_a_missing_field() {
    assert!(
        parse_json(r#"{"cursor":null}"#)
            .unwrap()
            .get("cursor")
            .unwrap()
            .is_null()
    );
}

#[test]
fn rejects_parser_sentinel_spoofing_but_accepts_it_as_text() {
    assert!(parse_json(r#"{"$serde_json::private::Number":"42"}"#).is_err());
    assert!(parse_json(r#"{"text":"$serde_json::private::Number"}"#).is_ok());
}

#[test]
fn handles_bom_unicode_escapes_and_trailing_junk() {
    assert!(parse_json("\u{feff}{\"title\":\"தமிழ் 🦀\"}").is_ok());
    assert!(parse_json(r#"{"a":"a\\\"b"}"#).is_ok());
    assert!(parse_json("{}[]").is_err());
}
