// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Tests runtime value type lookup.

#[cfg(feature = "all")]
use std::collections::HashMap;
#[cfg(feature = "all")]
use std::mem::size_of;
#[cfg(feature = "all")]
use std::time::Duration;

#[cfg(feature = "all")]
use bigdecimal::BigDecimal;
#[cfg(feature = "all")]
use num_bigint::BigInt;
use qubit_datatype::DataType;
use qubit_value::Value;
#[cfg(feature = "all")]
use qubit_value::ValueContainer;
#[cfg(feature = "all")]
use serde_json::Map as JsonMap;
#[cfg(feature = "all")]
use serde_json::Value as JsonValue;
#[cfg(feature = "all")]
use time::Date;
#[cfg(feature = "all")]
use time::Month;
#[cfg(feature = "all")]
use time::PrimitiveDateTime;
#[cfg(feature = "all")]
use time::Time;
#[cfg(feature = "all")]
use time::UtcDateTime;
#[cfg(feature = "all")]
use url::Url;

/// Constructs a concrete value for one datatype catalog entry.
///
/// # Parameters
///
/// * `data_type` - Catalog entry whose concrete value variant is required.
///
/// # Returns
///
/// A concrete value carrying `data_type`.
#[cfg(feature = "all")]
fn value_for_data_type(data_type: DataType) -> Value {
    match data_type {
        DataType::Bool => Value::Bool(false),
        DataType::Char => Value::Char('\0'),
        DataType::Int8 => Value::Int8(0),
        DataType::Int16 => Value::Int16(0),
        DataType::Int32 => Value::Int32(0),
        DataType::Int64 => Value::Int64(0),
        DataType::Int128 => Value::Int128(0),
        DataType::UInt8 => Value::UInt8(0),
        DataType::UInt16 => Value::UInt16(0),
        DataType::UInt32 => Value::UInt32(0),
        DataType::UInt64 => Value::UInt64(0),
        DataType::UInt128 => Value::UInt128(0),
        DataType::Float32 => Value::Float32(0.0),
        DataType::Float64 => Value::Float64(0.0),
        DataType::String => Value::String(String::new()),
        DataType::Date => Value::Date(
            Date::from_calendar_date(1970, Month::try_from(1).unwrap(), 1).expect("contract test date should be valid"),
        ),
        DataType::Time => Value::Time(Time::from_hms(0, 0, 0).expect("contract test time should be valid")),
        DataType::DateTime => Value::DateTime(PrimitiveDateTime::new(
            Date::from_calendar_date(1970, Month::January, 1).expect("contract test date should be valid"),
            Time::MIDNIGHT,
        )),
        DataType::Instant => {
            Value::Instant(UtcDateTime::from_unix_timestamp(0).expect("contract test instant should be valid"))
        }
        DataType::BigInteger => Value::BigInteger(BigInt::from(0)),
        DataType::BigDecimal => Value::BigDecimal(BigDecimal::from(0)),
        DataType::Duration => Value::Duration(Duration::ZERO),
        DataType::Url => {
            let url = Url::parse("https://example.com").expect("contract test URL should be valid");
            Value::new(url)
        }
        DataType::StringMap => Value::StringMap(HashMap::new()),
        DataType::Json => Value::Json(JsonValue::Null),
    }
}

/// Verifies values report their concrete runtime data type.
#[test]
fn test_value_type_table_reports_concrete_type() {
    assert_eq!(
        Value::Int32(7).data_type(),
        DataType::Int32,
        "an Int32 value must report the Int32 runtime data type"
    );
}

/// Verifies the complete value type table covers the datatype catalog.
#[cfg(feature = "all")]
#[test]
fn test_value_type_table_covers_all_data_types() {
    let actual = DataType::ALL
        .iter()
        .copied()
        .map(value_for_data_type)
        .map(|value| value.data_type())
        .collect::<Vec<_>>();

    assert_eq!(
        actual,
        DataType::ALL,
        "concrete value types must match the complete datatype catalog in order"
    );
}

/// Verifies the scalar container stays compact when the URL family is enabled.
#[cfg(feature = "all")]
#[test]
fn test_value_layout_with_all_features_is_compact() {
    let ordered_json_map_size = size_of::<JsonMap<String, JsonValue>>();
    let max_size = if ordered_json_map_size > 24 { 80 } else { 64 };
    assert!(
        size_of::<Value>() <= max_size,
        "Value must fit within the {max_size}-byte layout budget"
    );
    assert!(
        size_of::<ValueContainer>() <= max_size,
        "ValueContainer must fit within the {max_size}-byte layout budget"
    );
}
