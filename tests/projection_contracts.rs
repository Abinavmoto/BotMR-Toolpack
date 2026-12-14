use serde_json::{Value, json};
use toolpack::model::{Budget, Policy, Projection};
use toolpack::projection::{project, validate_policy, verify};

fn policy(pointer: &str, keep: &[&str], preserve: &[&str]) -> Policy {
    Policy {
        version: 1,
        name: "response-contract".into(),
        projections: vec![Projection {
            array_pointer: pointer.into(),
            keep: keep.iter().map(|value| (*value).into()).collect(),
        }],
        preserve: preserve.iter().map(|value| (*value).into()).collect(),
        budget: Budget::default(),
    }
}

fn fixture() -> Value {
    json!({
        "issues": [
            {"number": 9, "title": "First", "avatar": "SECRET_A", "labels": ["bug", "triaged"]},
            {"number": 2, "title": "Second", "avatar": "SECRET_B", "labels": []}
        ],
        "isError": false,
        "nextCursor": "cursor-2",
        "metadata": {"count": 2}
    })
}

fn standard_policy() -> Policy {
    policy(
        "/issues",
        &["number", "title", "labels"],
        &["/issues/*/number", "/issues/*/title"],
    )
}

fn has_code(outcome: &toolpack::model::ContractOutcome, code: &str) -> bool {
    outcome.violations.iter().any(|item| item.code == code)
}

#[test]
fn projection_preserves_rows_order_and_every_unselected_sibling() {
    let original = fixture();
    let result = project(&original, &standard_policy()).unwrap();
    assert_eq!(
        result.value,
        json!({
            "issues": [
                {"number": 9, "title": "First", "labels": ["bug", "triaged"]},
                {"number": 2, "title": "Second", "labels": []}
            ],
            "isError": false,
            "nextCursor": "cursor-2",
            "metadata": {"count": 2}
        })
    );
    assert_eq!(
        result.removed_paths,
        ["/issues/0/avatar", "/issues/1/avatar"]
    );
    assert_eq!(original["issues"][0]["avatar"], "SECRET_A");
    let checked = verify(&original, &result.value, &standard_policy()).unwrap();
    assert!(checked.violations.is_empty());
    assert_eq!(checked.checked_values, 4);
    assert!(checked.unexercised.is_empty());
}

#[test]
fn direct_fields_are_not_paths_and_kept_subtrees_remain_complete() {
    let original = json!({"rows": [{
        "name": "A", "a/b": {"nested": [1, 2, 3]}, "a": {"b": "different"}
    }]});
    let rules = policy("/rows", &["a/b"], &["/rows/*/a~1b/nested"]);
    let result = project(&original, &rules).unwrap();
    assert_eq!(
        result.value,
        json!({"rows": [{"a/b": {"nested": [1, 2, 3]}}]})
    );
    assert_eq!(result.removed_paths, ["/rows/0/a", "/rows/0/name"]);
    assert!(
        verify(&original, &result.value, &rules)
            .unwrap()
            .violations
            .is_empty()
    );
}

#[test]
fn escaped_pointer_keys_and_empty_keys_round_trip() {
    let original = json!({"a/b": {"~rows": [{
        "x/y": 42, "~key": true, "": "empty-key", "drop/slash~": "SECRET_VALUE"
    }]}});
    let rules = policy(
        "/a~1b/~0rows",
        &["x/y", "~key", ""],
        &[
            "/a~1b/~0rows/*/x~1y",
            "/a~1b/~0rows/*/~0key",
            "/a~1b/~0rows/*/",
        ],
    );
    let result = project(&original, &rules).unwrap();
    assert_eq!(result.removed_paths, ["/a~1b/~0rows/0/drop~1slash~0"]);
    let outcome = verify(&original, &result.value, &rules).unwrap();
    assert_eq!(outcome.checked_values, 3);
    assert!(outcome.violations.is_empty());

    // ~01 decodes to the literal ~1, not to a slash.
    let original = json!({"a~1b": [{"id": 1, "noise": 2}]});
    let rules = policy("/a~01b", &["id"], &["/a~01b/*/id"]);
    let result = project(&original, &rules).unwrap();
    assert!(
        verify(&original, &result.value, &rules)
            .unwrap()
            .violations
            .is_empty()
    );
}

#[test]
fn optional_keep_fields_may_be_absent_but_required_original_facts_may_not() {
    let original = json!({"rows": [{"id": 1, "name": "A"}, {"name": "B"}]});
    let rules = policy("/rows", &["id", "name", "optional"], &["/rows/*/id"]);
    let result = project(&original, &rules).unwrap();
    assert!(result.value["rows"][1].get("optional").is_none());
    let outcome = verify(&original, &result.value, &rules).unwrap();
    assert!(has_code(&outcome, "preserve_missing_original"));
    assert_eq!(outcome.checked_values, 1);
    assert_eq!(outcome.violations[0].path, "/rows/1/id");
}

#[test]
fn removing_a_required_field_is_detected_even_when_policy_explicitly_projects_it_out() {
    let original = fixture();
    let rules = policy("/issues", &["title"], &["/issues/*/number"]);
    let result = project(&original, &rules).unwrap();
    let outcome = verify(&original, &result.value, &rules).unwrap();
    assert!(!has_code(&outcome, "projection_mismatch"));
    assert!(has_code(&outcome, "preserve_missing_candidate"));
    assert_eq!(outcome.checked_values, 2);
}

#[test]
fn altered_fact_violates_both_projection_and_preservation() {
    let original = fixture();
    let rules = standard_policy();
    let mut candidate = project(&original, &rules).unwrap().value;
    candidate["issues"][0]["number"] = json!(999);
    let outcome = verify(&original, &candidate, &rules).unwrap();
    assert!(has_code(&outcome, "projection_mismatch"));
    assert!(has_code(&outcome, "preserve_changed"));
    assert!(
        outcome
            .violations
            .iter()
            .any(|item| item.path == "/issues/0/number")
    );
}

#[test]
fn dropped_and_reordered_rows_fail_even_with_no_preserve_patterns() {
    let original = fixture();
    let mut rules = standard_policy();
    rules.preserve.clear();
    let expected = project(&original, &rules).unwrap().value;
    let mut dropped = expected.clone();
    dropped["issues"].as_array_mut().unwrap().pop();
    assert!(has_code(
        &verify(&original, &dropped, &rules).unwrap(),
        "projection_mismatch"
    ));
    let mut reordered = expected;
    reordered["issues"].as_array_mut().unwrap().swap(0, 1);
    assert!(has_code(
        &verify(&original, &reordered, &rules).unwrap(),
        "projection_mismatch"
    ));
}

#[test]
fn error_flags_pagination_and_additional_fields_cannot_change_unannounced() {
    let original = fixture();
    let rules = standard_policy();
    let expected = project(&original, &rules).unwrap().value;
    for key in ["isError", "nextCursor", "metadata"] {
        let mut candidate = expected.clone();
        candidate.as_object_mut().unwrap().remove(key);
        let outcome = verify(&original, &candidate, &rules).unwrap();
        assert!(has_code(&outcome, "projection_mismatch"), "{key}");
    }
    let mut changed_error = expected.clone();
    changed_error["isError"] = json!(true);
    assert!(has_code(
        &verify(&original, &changed_error, &rules).unwrap(),
        "projection_mismatch"
    ));
    let mut extra = expected;
    extra["invented"] = json!("not in the tool response");
    assert!(has_code(
        &verify(&original, &extra, &rules).unwrap(),
        "projection_mismatch"
    ));
}

#[test]
fn empty_array_contract_is_unexercised_and_fails_conservatively() {
    let original = json!({"issues": [], "nextCursor": null});
    let rules = policy("/issues", &["number"], &["/issues/*/number"]);
    let result = project(&original, &rules).unwrap();
    let outcome = verify(&original, &result.value, &rules).unwrap();
    assert_eq!(outcome.checked_values, 0);
    assert_eq!(outcome.unexercised, ["/issues/*/number"]);
    assert!(has_code(&outcome, "preserve_unexercised"));
    assert!(!has_code(&outcome, "projection_mismatch"));
}

#[test]
fn nested_array_wildcards_exercise_available_rows_without_inventing_empty_rows() {
    let original = json!({"groups": [{"rows": []}, {"rows": [{"id": 7}, {"id": 8}]}]});
    let mut rules = policy("/groups", &["rows"], &["/groups/*/rows/*/id"]);
    let candidate = project(&original, &rules).unwrap().value;
    let outcome = verify(&original, &candidate, &rules).unwrap();
    assert!(outcome.violations.is_empty());
    assert_eq!(outcome.checked_values, 2);
    rules.preserve = vec!["/groups/0/rows/*/id".into()];
    assert!(has_code(
        &verify(&original, &candidate, &rules).unwrap(),
        "preserve_unexercised"
    ));
}

#[test]
fn wildcard_does_not_expand_object_properties() {
    let original = json!({"rows": {"one": {"id": 7}}});
    let mut rules = policy("/rows", &["id"], &["/rows/*/id"]);
    rules.projections.clear();
    let outcome = verify(&original, &original, &rules).unwrap();
    assert!(has_code(&outcome, "preserve_wildcard_non_array"));
    assert!(has_code(&outcome, "preserve_unexercised"));
}

#[test]
fn projections_must_be_nonoverlapping_after_pointer_decoding() {
    let mut rules = policy("/rows", &["id"], &[]);
    rules.projections.push(Projection {
        array_pointer: "/rows/0/children".into(),
        keep: vec![],
    });
    assert!(validate_policy(&rules).unwrap_err().contains("overlap"));
    rules.projections[1].array_pointer = "/rows".into();
    assert!(validate_policy(&rules).is_err());
    rules.projections[0].array_pointer = String::new();
    assert!(validate_policy(&rules).is_err());
    rules.projections[0].array_pointer = "/a~1b".into();
    rules.projections[1].array_pointer = "/a/b".into();
    assert!(validate_policy(&rules).is_ok());
    let original = json!({"a/b": [{"id": 1, "noise": 2}], "a": {"b": [{"x": 1}]}});
    let result = project(&original, &rules).unwrap();
    assert_eq!(result.value, json!({"a/b": [{"id": 1}], "a": {"b": [{}]}}));
}

#[test]
fn missing_arrays_nonarrays_and_nonobject_rows_are_rejected() {
    let rules = policy("/rows", &["id"], &[]);
    for original in [
        json!({}),
        json!({"rows": null}),
        json!({"rows": {}}),
        json!({"rows": [{"id": 1}, 7]}),
    ] {
        assert!(project(&original, &rules).is_err());
    }
}

#[test]
fn pointer_syntax_and_array_index_rules_are_strict() {
    for pointer in ["rows", "/rows~", "/rows~2", "#/rows"] {
        assert!(validate_policy(&policy(pointer, &["id"], &[])).is_err());
    }
    let rules = policy("/outer/01", &["id"], &[]);
    assert!(project(&json!({"outer": [[], [{"id": 1}]]}), &rules).is_err());
    assert!(project(&json!({"outer": {"01": [{"id": 1}]}}), &rules).is_ok());
}

#[test]
fn root_array_projection_and_empty_keep_are_explicit_and_valid() {
    let original = json!([{"id": 1}, {"id": 2}]);
    let rules = policy("", &[], &[]);
    let result = project(&original, &rules).unwrap();
    assert_eq!(result.value, json!([{}, {}]));
    assert_eq!(result.removed_paths, ["/0/id", "/1/id"]);
    assert!(
        verify(&original, &result.value, &rules)
            .unwrap()
            .violations
            .is_empty()
    );
}

#[test]
fn reports_never_include_removed_or_changed_secret_values() {
    let original = json!({"rows": [{"id": "SECRET_ORIGINAL", "private": "SECRET_REMOVED"}]});
    let rules = policy("/rows", &["id"], &["/rows/*/id"]);
    let projected = project(&original, &rules).unwrap();
    let mut candidate = projected.value;
    candidate["rows"][0]["id"] = json!("SECRET_CHANGED");
    let report = verify(&original, &candidate, &rules).unwrap();
    let serialized = serde_json::to_string(&report).unwrap();
    assert!(!serialized.contains("SECRET_"));
    assert!(
        projected
            .removed_paths
            .iter()
            .all(|path| !path.contains("SECRET_"))
    );
}

#[test]
fn object_order_is_irrelevant_but_duplicate_policy_fields_are_rejected() {
    let original: Value = serde_json::from_str("{\"b\":2,\"a\":1}").unwrap();
    let candidate: Value = serde_json::from_str("{\"a\":1,\"b\":2}").unwrap();
    let mut rules = policy("", &[], &[]);
    rules.projections.clear();
    assert!(
        verify(&original, &candidate, &rules)
            .unwrap()
            .violations
            .is_empty()
    );
    let mut duplicate_keep = policy("/rows", &["id", "id"], &[]);
    assert!(validate_policy(&duplicate_keep).is_err());
    duplicate_keep.projections[0].keep.pop();
    duplicate_keep.preserve = vec!["/rows/*/id".into(), "/rows/*/id".into()];
    assert!(validate_policy(&duplicate_keep).is_err());
}
