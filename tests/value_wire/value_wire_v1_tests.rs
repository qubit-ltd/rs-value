// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Regression tests for bounded `ValueWireV1` JSON decoding.

use std::io;
use std::io::Write;
#[cfg(feature = "big-decimal")]
use std::str::FromStr;

#[cfg(feature = "big-decimal")]
use bigdecimal::BigDecimal;
use qubit_budget::BudgetError;
use qubit_budget::json::JsonDecodeLimits;
use qubit_budget::json::JsonEncodeLimits;
use qubit_budget::json::JsonResource;
use qubit_value::MultiValues;
use qubit_value::NamedMultiValues;
use qubit_value::NamedValue;
use qubit_value::Value;
use qubit_value::ValueContainer;
use qubit_value::ValueWireDecodeError;
use qubit_value::ValueWireEncodeError;
use qubit_value::ValueWirePayloadRefV1;
use qubit_value::ValueWirePayloadV1;
use qubit_value::ValueWireRefV1;
use qubit_value::ValueWireV1;
use serde_json::error::Category as JsonCategory;
use serde_json::json;
use serde_json::to_vec;

/// Writer that rejects every write to verify error conversion.
struct FailingWriter;

impl Write for FailingWriter {
    /// Rejects the supplied bytes with a stable test error.
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "test writer"))
    }

    /// Does not flush because writes are always rejected.
    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Records accepted bytes and flushes, optionally failing after a byte prefix.
struct WriterProbe {
    bytes: Vec<u8>,
    remaining: Option<usize>,
    flush_calls: usize,
}

impl Write for WriterProbe {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        if self.remaining == Some(0) {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "prefix accepted"));
        }
        let accepted = self.remaining.map_or(input.len(), |n| n.min(input.len()));
        self.bytes.extend_from_slice(&input[..accepted]);
        if let Some(remaining) = &mut self.remaining {
            *remaining -= accepted;
        }
        Ok(accepted)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_calls += 1;
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "explicit flush"))
    }
}

/// Checks that encoding preserves a three-byte prefix and returns the writer
/// error without flushing.
fn assert_partial_writer<F>(expected: &[u8], encode: F)
where
    F: FnOnce(&mut WriterProbe) -> Result<(), ValueWireEncodeError>,
{
    let mut writer = WriterProbe {
        bytes: Vec::new(),
        remaining: Some(3),
        flush_calls: 0,
    };
    let error = encode(&mut writer).expect_err("I/O failure must be returned");
    match error {
        ValueWireEncodeError::Io(source) => {
            assert_eq!(source.kind(), io::ErrorKind::BrokenPipe);
        }
        other => panic!("unexpected encoding error: {other:?}"),
    }
    assert_eq!(writer.bytes, expected[..3]);
    assert_eq!(writer.flush_calls, 0);
}

/// Checks that encoding writes the complete document while leaving flushing to
/// the caller.
fn assert_writer_does_not_flush<F>(expected: &[u8], encode: F)
where
    F: FnOnce(&mut WriterProbe) -> Result<(), ValueWireEncodeError>,
{
    let mut writer = WriterProbe {
        bytes: Vec::new(),
        remaining: None,
        flush_calls: 0,
    };
    encode(&mut writer).expect("accepting all bytes completes encoding");
    assert_eq!(writer.bytes, expected);
    assert_eq!(writer.flush_calls, 0);
    assert_eq!(writer.flush().unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(writer.flush_calls, 1);
}

/// Checks that owned and borrowed envelope vectors and writers retain bytes.
fn assert_owned_borrowed_wire_bytes(owned: &ValueWireV1, borrowed: &ValueWireRefV1<'_>, expected: &[u8]) {
    assert_eq!(owned.to_json_vec().unwrap(), expected);
    assert_eq!(borrowed.to_json_vec().unwrap(), expected);
    let mut owned_output = Vec::new();
    let mut borrowed_output = Vec::new();
    owned.to_json_writer(&mut owned_output).unwrap();
    borrowed.to_json_writer(&mut borrowed_output).unwrap();
    assert_eq!(owned_output, expected);
    assert_eq!(borrowed_output, expected);
}

#[test]
fn test_value_wire_v1_default_json_limits_are_stable() {
    let decode = ValueWireV1::default_json_decode_limits();
    let encode = ValueWireV1::default_json_encode_limits();
    let limits = decode.value_limits();

    assert_eq!(decode.max_input_bytes(), Some(1_048_576));
    assert_eq!(encode.max_output_bytes(), Some(1_048_576));
    assert_eq!(limits.max_depth(), Some(64));
    assert_eq!(limits.max_nodes(), Some(100_000));
    assert_eq!(limits.max_sequence_items(), Some(4_096));
    assert_eq!(limits.max_map_entries(), Some(4_096));
    assert_eq!(limits.max_key_bytes(), Some(256 * 1024));
    assert_eq!(limits.max_string_bytes(), Some(256 * 1024));
    assert_eq!(limits.max_number_bytes(), Some(4_096));
}

#[test]
fn test_value_wire_v1_decode_json_slice_round_trips_with_default_limits() {
    let expected = ValueWireV1::try_from(ValueContainer::from(vec![1_i32, 2, 3])).expect("construct V1 wire");
    let input = to_vec(&expected).expect("wire value should serialize");

    let actual = ValueWireV1::decode_json_slice(&input).expect("bounded input should decode");

    assert_eq!(actual, expected);
}

#[test]
fn test_value_wire_v1_json_numbers_round_trip() {
    let expected = ValueWireV1::try_from(Value::Json(json!({
        "amount": 1.5,
        "items": [100.0, -0.0],
        "marker": {"$serde_json::private::Number": "1.5"},
    })))
    .expect("construct JSON wire value");
    let encoded = expected.to_json_vec().expect("encode JSON wire value");
    let decoded = ValueWireV1::decode_json_slice(&encoded).expect("decode JSON wire value");

    assert_eq!(
        decoded, expected,
        "JSON numbers and literal marker objects must remain distinct"
    );
    assert_eq!(decoded.to_json_vec().expect("re-encode JSON wire value"), encoded);
}

#[test]
fn test_value_wire_v1_decode_json_slice_honors_custom_limit() {
    let expected = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let input = to_vec(&expected).expect("wire value should serialize");
    let limits = JsonDecodeLimits::builder().max_input_bytes(input.len()).build();

    let actual =
        ValueWireV1::decode_json_slice_with_limits(&input, limits).expect("input at the byte limit should decode");

    assert_eq!(actual, expected);
}

#[test]
fn test_value_wire_v1_rejects_oversized_input_before_parsing() {
    let input = b"definitely not valid JSON";
    let limits = JsonDecodeLimits::builder().max_input_bytes(input.len() - 1).build();

    let error = ValueWireV1::decode_json_slice_with_limits(input, limits)
        .expect_err("oversized input must be rejected before JSON parsing");

    assert!(matches!(
        error,
        ValueWireDecodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::InputBytes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::InputBytes,
                ..
            }
        )
    ));
}

#[test]
fn test_value_wire_v1_reports_malformed_bounded_input_as_syntax() {
    let input = b"{\n  \"version\": 2,\n  \"value\": ???\n}";
    let limits = JsonDecodeLimits::builder().max_input_bytes(input.len()).build();

    let error =
        ValueWireV1::decode_json_slice_with_limits(input, limits).expect_err("malformed bounded input must fail");

    let ValueWireDecodeError::Syntax(source) = error else {
        panic!("malformed JSON must fail before version dispatch");
    };
    assert_eq!(source.line(), 3);
    assert!(source.column() > 0);
}

#[test]
fn test_value_wire_v1_reports_typed_mismatch_as_invalid_json() {
    let error =
        ValueWireV1::decode_json_slice(br#"{"version":1,"value":false}"#).expect_err("a boolean is not a V1 payload");

    let ValueWireDecodeError::InvalidJson(metadata) = error else {
        panic!("valid JSON with an invalid V1 DTO must be a typed decode error");
    };
    assert_eq!(metadata.classify(), JsonCategory::Data);
    assert_eq!((metadata.line(), metadata.column()), (0, 0));
    assert!(!metadata.to_string().contains("false"));
}

#[test]
fn test_value_wire_v1_decoding_honors_structural_budgets() {
    let scalar = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let string = ValueWireV1::try_from(ValueContainer::from("ready")).expect("construct string wire");
    let scalar_input = to_vec(&scalar).expect("scalar wire should serialize");
    let string_input = to_vec(&string).expect("string wire should serialize");
    let cases = [
        (
            scalar_input.as_slice(),
            JsonDecodeLimits::builder().max_depth(1).build(),
            JsonResource::Depth,
        ),
        (
            scalar_input.as_slice(),
            JsonDecodeLimits::builder().max_nodes(1).build(),
            JsonResource::Nodes,
        ),
        (
            string_input.as_slice(),
            JsonDecodeLimits::builder().max_string_bytes(1).build(),
            JsonResource::StringBytes,
        ),
    ];

    for (input, limits, resource) in cases {
        let result = ValueWireV1::decode_json_slice_with_limits(input, limits);
        assert!(
            matches!(
                result,
                Err(ValueWireDecodeError::Budget(
                    BudgetError::LimitExceeded { resource: actual, .. }
                        | BudgetError::Insufficient { resource: actual, .. }
                )) if actual == resource
            ),
            "unexpected resource error: {result:?}, expected {resource:?}"
        );
    }
}

#[test]
fn test_bounded_decode_reports_unsupported_version() {
    let error = ValueWireV1::decode_json_slice(br#"{"version":2,"value":{"scalar":{"int32":1}}}"#)
        .expect_err("version two must be rejected");

    assert!(matches!(
        error,
        ValueWireDecodeError::UnsupportedVersion { expected: 1, actual: 2 }
    ));
}

#[test]
fn test_bounded_decode_dispatches_after_reading_either_envelope_field_order() {
    for input in [
        br#"{"version":2,"value":{"unknown":{"key":1}}}"#.as_slice(),
        br#"{"value":{"unknown":{"key":1}},"version":2}"#.as_slice(),
    ] {
        let error = ValueWireV1::decode_json_slice(input).expect_err("version two must be rejected");
        assert!(matches!(
            error,
            ValueWireDecodeError::UnsupportedVersion { expected: 1, actual: 2 }
        ));

        let limits = JsonDecodeLimits::builder().max_input_bytes(input.len()).build();
        let error = ValueWireV1::decode_json_slice_with_limits(input, limits)
            .expect_err("explicitly limited decode must dispatch either field order");
        assert!(matches!(
            error,
            ValueWireDecodeError::UnsupportedVersion { expected: 1, actual: 2 }
        ));
    }
}

#[test]
fn test_bounded_decode_prefers_trailing_syntax_after_duplicate_key() {
    let input = br#"{"version":2,"value":{"k":0,"k":1}} extra"#;
    let error = ValueWireV1::decode_json_slice(input).expect_err("trailing input must be rejected");

    let ValueWireDecodeError::Syntax(source) = error else {
        panic!("trailing syntax must take precedence over duplicate-key materialization");
    };
    assert_eq!(source.line(), 1);
    assert_eq!(source.column(), 37);
}

#[test]
fn test_bounded_decode_prefers_node_budget_after_duplicate_key() {
    let input = br#"{"version":2,"value":{"k":0,"k":1},"rest":[]}"#;
    let limits = JsonDecodeLimits::builder().max_nodes(5).build();
    let error = ValueWireV1::decode_json_slice_with_limits(input, limits)
        .expect_err("node budget must be enforced despite duplicate keys");

    assert!(matches!(
        error,
        ValueWireDecodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::Nodes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::Nodes,
                ..
            }
        )
    ));
}

#[test]
fn test_bounded_decode_keeps_duplicate_key_error_private() {
    let input = br#"{"version":2,"value":{"k":0,"k":1}}"#;
    let error = ValueWireV1::decode_json_slice(input).expect_err("duplicate keys must fail");
    let ValueWireDecodeError::InvalidJson(metadata) = error else {
        panic!("a pure duplicate-key failure remains a data error");
    };

    assert_eq!(metadata.classify(), JsonCategory::Data);
    assert!(
        !metadata
            .to_string()
            .contains(std::str::from_utf8(input).expect("valid test input"))
    );
}

#[test]
fn test_bounded_decode_checks_all_json_before_unsupported_version_dispatch() {
    let duplicate_keys = [
        br#"{"version":2,"value":{"scalar":{"int32":1}},"version":2}"#.as_slice(),
        br#"{"version":2,"value":{"scalar":{"int32":1}},"v\u0065rsion":2}"#.as_slice(),
        br#"{"version":2,"value":{"unknown":{"key":1,"key":2}}}"#.as_slice(),
        br#"{"version":2,"value":{"unknown":{"key":1,"\u006bey":2}}}"#.as_slice(),
    ];
    for input in duplicate_keys {
        let error = ValueWireV1::decode_json_slice(input).expect_err("duplicate object keys must fail");
        assert!(matches!(error, ValueWireDecodeError::InvalidJson(_)));
    }

    let invalid_utf8 = b"{\"version\":2,\"value\":\xff}";
    let error = ValueWireV1::decode_json_slice(invalid_utf8).expect_err("invalid UTF-8 must fail");
    let ValueWireDecodeError::InvalidJson(metadata) = error else {
        panic!("invalid UTF-8 must be a safe data error before dispatch");
    };
    assert_eq!(metadata.classify(), JsonCategory::Data);
    assert_eq!((metadata.line(), metadata.column()), (0, 0));

    for input in [
        br#"{"version":2,"value":{"scalar":{"int32":1}}} trailing"#.as_slice(),
        br#"{"version":2,"value":{"scalar":{"int32":1}}"#.as_slice(),
    ] {
        let error = ValueWireV1::decode_json_slice(input).expect_err("trailing and truncated JSON must fail");
        let ValueWireDecodeError::Syntax(source) = error else {
            panic!("trailing or truncated JSON must fail before version dispatch");
        };
        assert!(source.line() > 0);
        assert!(source.column() > 0);
    }

    let input = br#"{"version":2,"value":{"unknown":true}}"#;
    let limits = JsonDecodeLimits::builder().max_input_bytes(input.len() - 1).build();
    let error = ValueWireV1::decode_json_slice_with_limits(input, limits)
        .expect_err("input budget must precede unsupported-version dispatch");
    assert!(matches!(
        error,
        ValueWireDecodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::InputBytes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::InputBytes,
                ..
            }
        )
    ));

    let limits = JsonDecodeLimits::builder().max_nodes(1).build();
    let error = ValueWireV1::decode_json_slice_with_limits(input, limits)
        .expect_err("structure budget must precede unsupported-version dispatch");
    assert!(matches!(
        error,
        ValueWireDecodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::Nodes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::Nodes,
                ..
            }
        )
    ));
}

#[test]
fn test_bounded_decode_dispatches_unknown_v2_payload_shape() {
    let input = br#"{"version":2,"value":{"v2":true}}"#;
    let error = ValueWireV1::decode_json_slice(input).expect_err("future versions do not need a known payload");
    assert!(matches!(
        error,
        ValueWireDecodeError::UnsupportedVersion { expected: 1, actual: 2 }
    ));
}

#[test]
fn test_bounded_decode_keeps_invalid_v1_envelopes_as_data_errors() {
    for input in [
        br#"{"version":1,"value":{"unknown":true}}"#.as_slice(),
        br#"{"version":256,"value":{"scalar":{"int32":1}}}"#.as_slice(),
        br#"{"version":1.0,"value":{"scalar":{"int32":1}}}"#.as_slice(),
        br#"{"version":"1","value":{"scalar":{"int32":1}}}"#.as_slice(),
        br#"{"value":{"scalar":{"int32":1}}}"#.as_slice(),
        br#"{"version":1,"value":{"scalar":{"int32":1}},"extra":true}"#.as_slice(),
    ] {
        let error = ValueWireV1::decode_json_slice(input).expect_err("invalid envelope must be rejected");
        assert!(
            matches!(error, ValueWireDecodeError::InvalidJson(_)),
            "invalid V1 shape and version types remain data errors: {error:?}"
        );
    }
}

#[test]
fn test_bounded_decode_reports_out_of_range_version_as_invalid_json() {
    let error = ValueWireV1::decode_json_slice(br#"{"version":256,"value":{"scalar":{"int32":1}}}"#)
        .expect_err("a version outside u8 must be rejected during typed decoding");

    assert!(matches!(error, ValueWireDecodeError::InvalidJson(_)));
}

#[test]
fn test_bounded_decode_reports_missing_version_as_invalid_json() {
    let error = ValueWireV1::decode_json_slice(br#"{"value":{"scalar":{"int32":1}}}"#)
        .expect_err("an envelope without a version must be rejected");

    assert!(matches!(error, ValueWireDecodeError::InvalidJson(_)));
}

#[test]
fn test_value_wire_v1_bounded_encoding_reports_budget_source() {
    let wire = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let error = wire
        .to_json_vec_with_limits(JsonEncodeLimits::builder().max_output_bytes(1).build())
        .expect_err("the encoded wire should exceed one byte");

    assert!(matches!(
        error,
        ValueWireEncodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::OutputBytes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::OutputBytes,
                ..
            }
        )
    ));
}

#[test]
fn test_value_wire_v1_default_encoding_round_trips() {
    let wire = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let encoded = wire.to_json_vec().expect("default limits should encode");

    assert_eq!(encoded, to_vec(&wire).expect("wire should serialize"));
    assert_eq!(
        ValueWireV1::decode_json_slice(&encoded).expect("default limits should decode"),
        wire
    );
}

#[test]
fn test_value_wire_v1_default_writer_encoding_matches_vec() {
    let wire = ValueWireV1::try_from(ValueContainer::from("ready")).expect("construct V1 wire");
    let mut output = Vec::new();

    wire.to_json_writer(&mut output)
        .expect("default limits should encode to writer");

    assert_eq!(output, wire.to_json_vec().expect("default limits should encode"));
}

#[test]
fn test_value_wire_ref_v1_bounded_encoding_matches_owned_wire() {
    let value = ValueContainer::from(42_i32);
    let owned = ValueWireV1::try_from(value.clone()).expect("construct V1 wire");
    let borrowed = ValueWireRefV1::try_from(&value).expect("construct borrowed V1 wire");

    assert_eq!(
        borrowed
            .to_json_vec_with_limits(ValueWireV1::default_json_encode_limits())
            .expect("borrowed wire should encode"),
        owned.to_json_vec().expect("owned wire should encode")
    );
}

#[test]
fn test_wire_bytes_preserve_signed_zero_across_shapes_and_public_writers() {
    macro_rules! check_signed_zero {
        ($value:ident, $number:ty, $tag:literal) => {{
            let positive = Value::$value(0.0 as $number);
            let negative = Value::$value(-0.0 as $number);
            assert_eq!(positive, negative, "Rust Eq normalizes signed zero");
            let positive_wire = ValueWireV1::try_from(positive).unwrap();
            let negative_wire = ValueWireV1::try_from(negative).unwrap();
            let positive_scalar = concat!(
                r#"{"version":1,"value":{"scalar":{""#,
                $tag,
                r#"":0.0}}}"#
            );
            let negative_scalar = concat!(
                r#"{"version":1,"value":{"scalar":{""#,
                $tag,
                r#"":-0.0}}}"#
            );
            assert_eq!(positive_wire.to_json_vec().unwrap(), positive_scalar.as_bytes());
            assert_eq!(negative_wire.to_json_vec().unwrap(), negative_scalar.as_bytes());

            let positive = Value::$value(0.0 as $number);
            let negative = Value::$value(-0.0 as $number);
            let owned_positive = ValueWireV1::try_from(positive.clone()).unwrap();
            let owned_negative = ValueWireV1::try_from(negative.clone()).unwrap();
            let borrowed_positive = ValueWireRefV1::try_from(&positive).unwrap();
            let borrowed_negative = ValueWireRefV1::try_from(&negative).unwrap();
            assert_eq!(owned_positive.to_json_vec().unwrap(), positive_scalar.as_bytes());
            assert_eq!(owned_negative.to_json_vec().unwrap(), negative_scalar.as_bytes());
            assert_eq!(borrowed_positive.to_json_vec().unwrap(), positive_scalar.as_bytes());
            assert_eq!(borrowed_negative.to_json_vec().unwrap(), negative_scalar.as_bytes());
            let mut owned_positive_output = Vec::new();
            let mut owned_negative_output = Vec::new();
            let mut borrowed_positive_output = Vec::new();
            let mut borrowed_negative_output = Vec::new();
            owned_positive.to_json_writer(&mut owned_positive_output).unwrap();
            owned_negative.to_json_writer(&mut owned_negative_output).unwrap();
            borrowed_positive.to_json_writer(&mut borrowed_positive_output).unwrap();
            borrowed_negative.to_json_writer(&mut borrowed_negative_output).unwrap();
            assert_eq!(owned_positive_output, positive_scalar.as_bytes());
            assert_eq!(owned_negative_output, negative_scalar.as_bytes());
            assert_eq!(borrowed_positive_output, positive_scalar.as_bytes());
            assert_eq!(borrowed_negative_output, negative_scalar.as_bytes());

            let positive_named = NamedValue::new("signed-zero", Value::$value(0.0 as $number));
            let negative_named = NamedValue::new("signed-zero", Value::$value(-0.0 as $number));
            let positive_named_json = format!(
                r#"{{"name":"signed-zero","value":{{"version":1,"value":{{"scalar":{{"{tag}":0.0}}}}}}}}"#,
                tag = $tag,
            );
            let negative_named_json = format!(
                r#"{{"name":"signed-zero","value":{{"version":1,"value":{{"scalar":{{"{tag}":-0.0}}}}}}}}"#,
                tag = $tag,
            );
            assert_eq!(to_vec(&positive_named).unwrap(), positive_named_json.as_bytes());
            assert_eq!(to_vec(&negative_named).unwrap(), negative_named_json.as_bytes());

            let positive_values = MultiValues::new([0.0 as $number]);
            let negative_values = MultiValues::new([-0.0 as $number]);
            assert_eq!(positive_values, negative_values, "single-item collection Eq normalizes signed zero");
            let positive_borrowed = ValueWireRefV1::try_from(&positive_values).unwrap();
            let negative_borrowed = ValueWireRefV1::try_from(&negative_values).unwrap();
            let positive_wire = ValueWireV1::try_from(positive_values.clone()).unwrap();
            let negative_wire = ValueWireV1::try_from(negative_values.clone()).unwrap();
            let positive_collection = concat!(
                r#"{"version":1,"value":{"collection":{""#,
                $tag,
                r#"":[0.0]}}}"#
            );
            let negative_collection = concat!(
                r#"{"version":1,"value":{"collection":{""#,
                $tag,
                r#"":[-0.0]}}}"#
            );
            assert_owned_borrowed_wire_bytes(
                &positive_wire,
                &positive_borrowed,
                positive_collection.as_bytes(),
            );
            assert_owned_borrowed_wire_bytes(
                &negative_wire,
                &negative_borrowed,
                negative_collection.as_bytes(),
            );
        }};
    }

    check_signed_zero!(Float32, f32, "float32");
    check_signed_zero!(Float64, f64, "float64");
}

#[cfg(feature = "big-decimal")]
#[test]
fn test_wire_bytes_preserve_big_decimal_representation_across_shapes() {
    let one_decimal = BigDecimal::from_str("1.0").unwrap();
    let two_decimals = BigDecimal::from_str("1.00").unwrap();
    assert_eq!(one_decimal, two_decimals, "BigDecimal Eq is numeric");

    let one_scalar = Value::BigDecimal(one_decimal.clone());
    let two_scalar = Value::BigDecimal(two_decimals.clone());
    assert_eq!(one_scalar, two_scalar);
    let one_wire = ValueWireV1::try_from(one_scalar.clone()).unwrap();
    let two_wire = ValueWireV1::try_from(two_scalar.clone()).unwrap();
    assert_eq!(
        one_wire.to_json_vec().unwrap(),
        br#"{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"10","scale":1}}}}"#
    );
    assert_eq!(
        two_wire.to_json_vec().unwrap(),
        br#"{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"100","scale":2}}}}"#
    );
    let one_scalar_borrowed = ValueWireRefV1::try_from(&one_scalar).unwrap();
    let two_scalar_borrowed = ValueWireRefV1::try_from(&two_scalar).unwrap();
    assert_owned_borrowed_wire_bytes(
        &one_wire,
        &one_scalar_borrowed,
        br#"{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"10","scale":1}}}}"#,
    );
    assert_owned_borrowed_wire_bytes(
        &two_wire,
        &two_scalar_borrowed,
        br#"{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"100","scale":2}}}}"#,
    );
    let one_named = NamedValue::new("decimal", one_scalar);
    let two_named = NamedValue::new("decimal", two_scalar);
    assert_eq!(
        to_vec(&one_named).unwrap(),
        br#"{"name":"decimal","value":{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"10","scale":1}}}}}"#
    );
    assert_eq!(
        to_vec(&two_named).unwrap(),
        br#"{"name":"decimal","value":{"version":1,"value":{"scalar":{"bigdecimal":{"coefficient":"100","scale":2}}}}}"#
    );

    let one_values = MultiValues::new([one_decimal]);
    let two_values = MultiValues::new([two_decimals]);
    assert_eq!(one_values, two_values, "single-item BigDecimal collection Eq is numeric");
    let one_borrowed = ValueWireRefV1::try_from(&one_values).unwrap();
    let two_borrowed = ValueWireRefV1::try_from(&two_values).unwrap();
    let one_wire = ValueWireV1::try_from(one_values.clone()).unwrap();
    let two_wire = ValueWireV1::try_from(two_values.clone()).unwrap();
    let one_bytes = one_wire.to_json_vec().unwrap();
    let two_bytes = two_wire.to_json_vec().unwrap();
    let one_expected =
        br#"{"version":1,"value":{"collection":{"bigdecimal":[{"coefficient":"10","scale":1}]}}}"#;
    let two_expected =
        br#"{"version":1,"value":{"collection":{"bigdecimal":[{"coefficient":"100","scale":2}]}}}"#;
    assert_eq!(one_bytes, one_expected);
    assert_eq!(two_bytes, two_expected);
    assert_owned_borrowed_wire_bytes(&one_wire, &one_borrowed, one_expected);
    assert_owned_borrowed_wire_bytes(&two_wire, &two_borrowed, two_expected);
}

#[test]
fn test_owned_and_borrowed_writers_match_vecs_and_named_inner_wire_is_stable() {
    let value = ValueContainer::from(42_i32);
    let owned = ValueWireV1::try_from(value.clone()).unwrap();
    let borrowed = ValueWireRefV1::try_from(&value).unwrap();
    let owned_bytes = owned.to_json_vec().unwrap();
    let borrowed_bytes = borrowed.to_json_vec().unwrap();
    assert_eq!(owned_bytes, borrowed_bytes);
    let mut owned_writer = Vec::new();
    let mut borrowed_writer = Vec::new();
    owned.to_json_writer(&mut owned_writer).unwrap();
    borrowed.to_json_writer(&mut borrowed_writer).unwrap();
    assert_eq!(owned_writer, owned_bytes);
    assert_eq!(borrowed_writer, borrowed_bytes);

    let payload = ValueWirePayloadV1::try_from(Value::Int32(42)).unwrap();
    let payload_value = Value::Int32(42);
    let payload_ref = ValueWirePayloadRefV1::from_value(&payload_value).unwrap();
    let owned_payload_bytes = payload.to_json_vec().unwrap();
    let borrowed_payload_bytes = payload_ref.to_json_vec().unwrap();
    assert_eq!(owned_payload_bytes, borrowed_payload_bytes);
    let mut owned_payload_writer = Vec::new();
    let mut borrowed_payload_writer = Vec::new();
    payload.to_json_writer(&mut owned_payload_writer).unwrap();
    payload_ref.to_json_writer(&mut borrowed_payload_writer).unwrap();
    assert_eq!(owned_payload_writer, owned_payload_bytes);
    assert_eq!(borrowed_payload_writer, borrowed_payload_bytes);

    let named = NamedValue::new("answer", Value::Int32(42));
    let named_bytes = to_vec(&named).unwrap();
    assert_eq!(
        named_bytes,
        br#"{"name":"answer","value":{"version":1,"value":{"scalar":{"int32":42}}}}"#
    );
}

#[test]
fn test_value_wire_v1_encoding_honors_structural_budgets() {
    let scalar = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let collection = ValueWireV1::try_from(ValueContainer::from(vec![1_i32, 2])).expect("construct collection wire");
    let cases = [
        (
            scalar.to_json_vec_with_limits(JsonEncodeLimits::builder().max_depth(1).build()),
            JsonResource::Depth,
        ),
        (
            scalar.to_json_vec_with_limits(JsonEncodeLimits::builder().max_nodes(1).build()),
            JsonResource::Nodes,
        ),
        (
            collection.to_json_vec_with_limits(JsonEncodeLimits::builder().max_sequence_items(1).build()),
            JsonResource::SequenceItems,
        ),
        (
            scalar.to_json_vec_with_limits(JsonEncodeLimits::builder().max_map_entries(1).build()),
            JsonResource::MapEntries,
        ),
        (
            scalar.to_json_vec_with_limits(JsonEncodeLimits::builder().max_key_bytes(1).build()),
            JsonResource::KeyBytes,
        ),
        (
            ValueWireV1::try_from(ValueContainer::from("ready"))
                .expect("construct string wire")
                .to_json_vec_with_limits(JsonEncodeLimits::builder().max_string_bytes(1).build()),
            JsonResource::StringBytes,
        ),
        (
            scalar.to_json_vec_with_limits(JsonEncodeLimits::builder().max_number_bytes(0).build()),
            JsonResource::NumberBytes,
        ),
    ];

    for (result, resource) in cases {
        assert!(
            matches!(
                result,
                Err(ValueWireEncodeError::Budget(
                    BudgetError::LimitExceeded { resource: actual, .. }
                        | BudgetError::Insufficient { resource: actual, .. }
                )) if actual == resource
            ),
            "unexpected resource error: {result:?}, expected {resource:?}"
        );
    }
}

#[test]
fn test_value_wire_v1_writer_maps_io_errors() {
    let wire = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");

    let error = wire
        .to_json_writer(FailingWriter)
        .expect_err("writer failure should be returned");

    assert!(matches!(error, ValueWireEncodeError::Io(_)));
}

#[test]
fn test_value_wire_v1_writer_budget_failure_does_not_write() {
    let wire = ValueWireV1::try_from(ValueContainer::from(42_i32)).expect("construct V1 wire");
    let mut output = Vec::new();

    let error = wire
        .to_json_writer_with_limits(&mut output, JsonEncodeLimits::builder().max_output_bytes(1).build())
        .expect_err("output budget should reject the document");

    assert!(matches!(
        error,
        ValueWireEncodeError::Budget(
            BudgetError::LimitExceeded {
                resource: JsonResource::OutputBytes,
                ..
            } | BudgetError::Insufficient {
                resource: JsonResource::OutputBytes,
                ..
            }
        )
    ));
    assert!(output.is_empty());
}

#[test]
fn test_public_wire_writers_preserve_io_and_flush_contracts() {
    let scalar = Value::new(42_i32);
    let values = MultiValues::new([1_i32, 2]);
    let owned = ValueWireV1::try_from(scalar.clone()).unwrap();
    let borrowed = ValueWireRefV1::from_value(&scalar).unwrap();
    let payload = ValueWirePayloadV1::try_from(scalar.clone()).unwrap();
    let payload_ref = ValueWirePayloadRefV1::from_value(&scalar).unwrap();
    let named = NamedValue::new("answer", scalar.clone());
    let named_values = NamedMultiValues::new("items", values);

    macro_rules! check_writer {
        ($dto:expr) => {{
            let dto = &$dto;
            let expected = dto.to_json_vec().unwrap();
            assert_partial_writer(&expected, |writer| dto.to_json_writer(writer));
            assert_partial_writer(&expected, |writer| {
                dto.to_json_writer_with_limits(writer, JsonEncodeLimits::builder().max_output_bytes(4096).build())
            });
            assert_writer_does_not_flush(&expected, |writer| dto.to_json_writer(writer));
            assert_writer_does_not_flush(&expected, |writer| {
                dto.to_json_writer_with_limits(writer, JsonEncodeLimits::builder().max_output_bytes(4096).build())
            });
        }};
    }

    check_writer!(owned);
    check_writer!(borrowed);
    check_writer!(payload);
    check_writer!(payload_ref);
    check_writer!(named);
    check_writer!(named_values);
}
