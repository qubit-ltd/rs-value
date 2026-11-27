// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

use qubit_datatype::DataType;
use qubit_value::MultiValues;
use qubit_value::Value;
use qubit_value::ValueError;

#[test]
fn test_multi_values_generic_adders_append_expected_values() {
    let mut values = MultiValues::String(vec!["a".to_string()]);
    values
        .add("b".to_string())
        .expect("adding one string to string values should succeed");
    values
        .add(vec!["c".to_string(), "d".to_string()])
        .expect("adding an owned string vector to string values should succeed");
    values
        .add(&["e".to_string()][..])
        .expect("adding a borrowed string slice to string values should succeed");

    assert_eq!(
        values
            .get_strings()
            .expect("string additions should preserve the string variant"),
        &["a", "b", "c", "d", "e"],
        "generic adders should append each input in order after existing values"
    );
}

#[test]
fn test_push_preserves_order_and_type() {
    let mut storage = Vec::with_capacity(4);
    storage.push(1_i32);
    let mut values = MultiValues::from(storage);
    values.push(2_i32).unwrap();
    assert_eq!(values.get_int32s().unwrap(), &[1, 2]);
    let before = values.clone();
    assert!(matches!(
        values.push(true),
        Err(ValueError::TypeMismatch {
            expected: DataType::Int32,
            actual: DataType::Bool,
        })
    ));
    assert_eq!(values, before);
}

#[test]
fn test_push_handles_unset_and_empty_collections() {
    let mut unset = MultiValues::new_unset(DataType::Int32);
    unset.push(Value::new_unset(DataType::Int32)).unwrap();
    assert!(unset.is_unset());
    unset.push(9_i32).unwrap();
    assert_eq!(unset.get_int32s().unwrap(), &[9]);

    let mut empty = MultiValues::Int32(Vec::new());
    empty.push(10_i32).unwrap();
    assert_eq!(empty.get_int32s().unwrap(), &[10]);
}

#[test]
fn test_push_rejects_unset_type_mismatch_without_mutation() {
    let mut values = MultiValues::Int32(vec![3]);
    let before = values.clone();
    assert!(matches!(
        values.push(Value::new_unset(DataType::Bool)),
        Err(ValueError::TypeMismatch {
            expected: DataType::Int32,
            actual: DataType::Bool,
        })
    ));
    assert_eq!(values, before);
}

#[test]
fn test_push_moves_owned_string_and_preserves_float_runtime_values() {
    let owned = String::from("owned");
    let pointer = owned.as_ptr();
    let mut strings = MultiValues::String(Vec::new());
    strings.push(owned).unwrap();
    assert_eq!(strings.get_strings().unwrap()[0].as_ptr(), pointer);

    let mut f32s = MultiValues::Float32(vec![0.0]);
    f32s.push(f32::NAN).unwrap();
    f32s.push(f32::INFINITY).unwrap();
    let got = f32s.get_float32s().unwrap();
    assert!(got[1].is_nan());
    assert!(got[2].is_infinite());

    let mut f64s = MultiValues::Float64(vec![0.0]);
    f64s.push(f64::NEG_INFINITY).unwrap();
    f64s.push(f64::NAN).unwrap();
    let got = f64s.get_float64s().unwrap();
    assert!(got[1].is_infinite());
    assert!(got[2].is_nan());
}

#[cfg(feature = "json")]
#[test]
fn test_push_dispatches_feature_gated_json_values() {
    let mut values = MultiValues::Json(Vec::new());
    values.push(serde_json::json!({"ok": true})).unwrap();
    assert_eq!(values.get_jsons().unwrap(), &[serde_json::json!({"ok": true})]);
}
