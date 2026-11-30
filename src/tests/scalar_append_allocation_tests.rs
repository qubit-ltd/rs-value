// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Single scalar appends reuse existing vector capacity.

use qubit_datatype::DataType;

use crate::MultiValues;
use crate::ValueContainer;
use crate::tests::allocation_support::measure_allocations;

#[test]
fn test_multi_values_push_int32_reuses_capacity_without_allocating() {
    let mut storage = Vec::with_capacity(3);
    storage.push(1);
    let mut values = MultiValues::from(storage);
    let appended = 2_i32;

    let (result, allocations, bytes) = measure_allocations(|| values.push(appended));

    assert!(result.is_ok());
    assert_eq!((allocations, bytes), (0, 0));
    assert_eq!(values.data_type(), DataType::Int32);
    assert_eq!(values.get_int32s().unwrap(), &[1, 2]);
}

#[test]
fn test_multi_values_push_string_reuses_capacity_without_allocating() {
    let mut storage = Vec::with_capacity(3);
    storage.push("first".to_owned());
    let mut values = MultiValues::from(storage);
    let appended = String::from("second");

    let (result, allocations, bytes) = measure_allocations(|| values.push(appended));

    assert!(result.is_ok());
    assert_eq!((allocations, bytes), (0, 0));
    assert_eq!(values.data_type(), DataType::String);
    assert_eq!(
        values.get_strings().unwrap(),
        &[String::from("first"), String::from("second")]
    );
}

#[test]
fn test_value_container_add_int32_reuses_capacity_without_allocating() {
    let mut storage = Vec::with_capacity(3);
    storage.push(1);
    let mut values = ValueContainer::from(storage);
    let appended = 2_i32;

    let (result, allocations, bytes) = measure_allocations(|| values.add(appended));

    assert!(result.is_ok());
    assert_eq!((allocations, bytes), (0, 0));
    assert_eq!(values.data_type(), DataType::Int32);
    assert_eq!(values.as_collection().unwrap().get_int32s().unwrap(), &[1, 2]);
}

#[test]
fn test_value_container_add_string_reuses_capacity_without_allocating() {
    let mut storage = Vec::with_capacity(3);
    storage.push("first".to_owned());
    let mut values = ValueContainer::from(storage);
    let appended = String::from("second");

    let (result, allocations, bytes) = measure_allocations(|| values.add(appended));

    assert!(result.is_ok());
    assert_eq!((allocations, bytes), (0, 0));
    assert_eq!(values.data_type(), DataType::String);
    assert_eq!(
        values.as_collection().unwrap().get_strings().unwrap(),
        &[String::from("first"), String::from("second")]
    );
}
