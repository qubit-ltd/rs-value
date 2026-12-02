// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Public temporal Wire and natural JSON compatibility contracts.

#[cfg(all(feature = "converter", feature = "json"))]
use qubit_datatype::ConversionLimits;
#[cfg(all(feature = "converter", feature = "json"))]
use qubit_datatype::ConversionOperationLimits;
use qubit_value::MultiValues;
use qubit_value::NamedMultiValues;
use qubit_value::NamedValue;
use qubit_value::Value;
use qubit_value::ValueContainer;
use qubit_value::ValueWirePayloadRefV1;
use qubit_value::ValueWirePayloadV1;
#[cfg(feature = "json")]
use qubit_value::ValueWirePayloadV1Seed;
use qubit_value::ValueWireRefV1;
use qubit_value::ValueWireV1;
#[cfg(feature = "json")]
use qubit_value::ValueWireV1Seed;
#[cfg(feature = "json")]
use serde::de::DeserializeSeed;
#[cfg(feature = "json")]
use serde_json::json;
use time::Date;
use time::Month;
use time::PrimitiveDateTime;
use time::Time;
use time::UtcDateTime;

fn temporal_values() -> (Time, PrimitiveDateTime, UtcDateTime) {
    let time = Time::from_hms_nano(1, 2, 3, 120_000_000).expect("valid fractional time");
    let date = Date::from_calendar_date(2026, Month::January, 2).expect("valid date");
    let datetime = PrimitiveDateTime::new(date, time);
    let instant = datetime.assume_utc().into();
    (time, datetime, instant)
}

#[cfg(feature = "json")]
#[test]
fn test_wire_rejects_fractional_zero_and_accepts_canonical_seconds() {
    for (tag, canonical, noncanonical) in [
        ("time", "01:02:03", "01:02:03.0"),
        ("datetime", "2026-01-02T01:02:03", "2026-01-02T01:02:03.0"),
        ("instant", "2026-01-02T01:02:03Z", "2026-01-02T01:02:03.0Z"),
    ] {
        for form in ["scalar", "collection"] {
            let item = if form == "scalar" {
                format!(r#"{{"{tag}":"{canonical}"}}"#)
            } else {
                format!(r#"{{"{tag}":["{canonical}"]}}"#)
            };
            let bad_item = if form == "scalar" {
                format!(r#"{{"{tag}":"{noncanonical}"}}"#)
            } else {
                format!(r#"{{"{tag}":["{noncanonical}"]}}"#)
            };
            for wrapper in ["envelope", "payload"] {
                let (good, bad) = if wrapper == "envelope" {
                    (
                        format!(r#"{{"version":1,"value":{{"{form}":{item}}}}}"#),
                        format!(r#"{{"version":1,"value":{{"{form}":{bad_item}}}}}"#),
                    )
                } else {
                    (
                        format!(r#"{{"{form}":{item}}}"#),
                        format!(r#"{{"{form}":{bad_item}}}"#),
                    )
                };
                if wrapper == "envelope" {
                    assert!(
                        ValueWireV1::decode_json_slice(good.as_bytes()).is_ok(),
                        "{good}"
                    );
                    assert!(
                        ValueWireV1::decode_json_slice(bad.as_bytes()).is_err(),
                        "{bad}"
                    );
                } else {
                    let mut good_de = serde_json::Deserializer::from_str(&good);
                    let mut bad_de = serde_json::Deserializer::from_str(&bad);
                    assert!(
                        ValueWirePayloadV1Seed::new()
                            .deserialize(&mut good_de)
                            .is_ok(),
                        "{good}"
                    );
                    assert!(
                        ValueWirePayloadV1Seed::new()
                            .deserialize(&mut bad_de)
                            .is_err(),
                        "{bad}"
                    );
                }
            }
        }
        let wire = format!(r#"{{"version":1,"value":{{"scalar":{{"{tag}":"{canonical}"}}}}}}"#);
        let wire_bad =
            format!(r#"{{"version":1,"value":{{"scalar":{{"{tag}":"{noncanonical}"}}}}}}"#);
        let mut good_de = serde_json::Deserializer::from_str(&wire);
        let mut bad_de = serde_json::Deserializer::from_str(&wire_bad);
        assert!(
            ValueWireV1Seed::new().deserialize(&mut good_de).is_ok(),
            "{wire}"
        );
        assert!(
            ValueWireV1Seed::new().deserialize(&mut bad_de).is_err(),
            "{wire_bad}"
        );
        let named_scalar = format!(
            r#"{{"name":"clock","value":{{"version":1,"value":{{"scalar":{{"{tag}":"{canonical}"}}}}}}}}"#
        );
        let named_scalar_bad = format!(
            r#"{{"name":"clock","value":{{"version":1,"value":{{"scalar":{{"{tag}":"{noncanonical}"}}}}}}}}"#
        );
        assert!(
            serde_json::from_str::<NamedValue>(&named_scalar).is_ok(),
            "{named_scalar}"
        );
        assert!(
            serde_json::from_str::<NamedValue>(&named_scalar_bad).is_err(),
            "{named_scalar_bad}"
        );
        let named_collection = format!(
            r#"{{"name":"clocks","value":{{"version":1,"value":{{"collection":{{"{tag}":["{canonical}"]}}}}}}}}"#
        );
        let named_collection_bad = format!(
            r#"{{"name":"clocks","value":{{"version":1,"value":{{"collection":{{"{tag}":["{noncanonical}"]}}}}}}}}"#
        );
        assert!(
            serde_json::from_str::<NamedMultiValues>(&named_collection).is_ok(),
            "{named_collection}"
        );
        assert!(
            serde_json::from_str::<NamedMultiValues>(&named_collection_bad).is_err(),
            "{named_collection_bad}"
        );
    }

    let date = Date::from_calendar_date(2026, Month::January, 2).expect("valid date");
    let time = Time::from_hms(1, 2, 3).expect("valid time");
    let datetime = PrimitiveDateTime::new(date, time);
    let instant: UtcDateTime = datetime.assume_utc().into();
    for (container, expected) in [
        (ValueContainer::Scalar(Value::Time(time)), "01:02:03"),
        (
            ValueContainer::Scalar(Value::DateTime(datetime)),
            "2026-01-02T01:02:03",
        ),
        (
            ValueContainer::Scalar(Value::Instant(instant)),
            "2026-01-02T01:02:03Z",
        ),
        (
            ValueContainer::Collection(MultiValues::Time(vec![time])),
            "01:02:03",
        ),
        (
            ValueContainer::Collection(MultiValues::DateTime(vec![datetime])),
            "2026-01-02T01:02:03",
        ),
        (
            ValueContainer::Collection(MultiValues::Instant(vec![instant])),
            "2026-01-02T01:02:03Z",
        ),
    ] {
        let wire =
            ValueWireV1::try_from(container).expect("temporal value has a V1 representation");
        let encoded = serde_json::to_string(&wire).expect("direct Serde serialization succeeds");
        assert!(encoded.contains(expected), "{encoded}");
        assert!(!encoded.contains(".0"), "{encoded}");
    }
}

#[cfg(feature = "json")]
#[test]
fn test_wire_reads_historical_precision_and_rewrites_canonically() {
    for (tag, historical, canonical) in [
        ("time", "01:02:03.120", "01:02:03.120"),
        ("datetime", "2026-01-02T01:02:03.120", "2026-01-02T01:02:03.120"),
        ("instant", "2026-01-02T01:02:03.120Z", "2026-01-02T01:02:03.120Z"),
        ("time", "01:02:03.123456", "01:02:03.123456"),
        ("datetime", "2026-01-02T01:02:03.123456", "2026-01-02T01:02:03.123456"),
        ("instant", "2026-01-02T01:02:03.123456Z", "2026-01-02T01:02:03.123456Z"),
        ("time", "01:02:03.123456789", "01:02:03.123456789"),
        (
            "datetime",
            "2026-01-02T01:02:03.123456789",
            "2026-01-02T01:02:03.123456789",
        ),
        (
            "instant",
            "2026-01-02T01:02:03.123456789Z",
            "2026-01-02T01:02:03.123456789Z",
        ),
    ] {
        let fixture = format!(r#"{{"version":1,"value":{{"scalar":{{"{tag}":"{historical}"}}}}}}"#);
        let canonical = format!(r#"{{"version":1,"value":{{"scalar":{{"{tag}":"{canonical}"}}}}}}"#);
        let decoded = ValueWireV1::decode_json_slice(fixture.as_bytes()).expect("historical V1 fraction should decode");
        assert_eq!(
            serde_json::to_value(decoded).unwrap(),
            serde_json::from_str::<serde_json::Value>(&canonical).unwrap()
        );
    }

    let short = br#"{"version":1,"value":{"scalar":{"time":"01:02:03.12"}}}"#;
    let decoded = ValueWireV1::decode_json_slice(short).expect("the baseline short form remains readable");
    assert_eq!(
        serde_json::to_value(decoded).unwrap(),
        json!({"version":1,"value":{"scalar":{"time":"01:02:03.120"}}})
    );

    let short = br#"{"version":1,"value":{"collection":{"time":["01:02:03.12"]}}}"#;
    let decoded = ValueWireV1::decode_json_slice(short).expect("short collection values remain readable");
    assert_eq!(
        serde_json::to_value(decoded).unwrap(),
        json!({"version":1,"value":{"collection":{"time":["01:02:03.120"]}}})
    );

    for (input, canonical) in [
        (
            r#"{"version":1,"value":{"scalar":{"datetime":"2026-01-02T01:02:03.12"}}}"#,
            "2026-01-02T01:02:03.120",
        ),
        (
            r#"{"version":1,"value":{"scalar":{"instant":"2026-01-02T01:02:03.12Z"}}}"#,
            "2026-01-02T01:02:03.120Z",
        ),
        (
            r#"{"version":1,"value":{"collection":{"datetime":["2026-01-02T01:02:03.12"]}}}"#,
            "2026-01-02T01:02:03.120",
        ),
        (
            r#"{"version":1,"value":{"collection":{"instant":["2026-01-02T01:02:03.12Z"]}}}"#,
            "2026-01-02T01:02:03.120Z",
        ),
    ] {
        let decoded =
            ValueWireV1::decode_json_slice(input.as_bytes()).expect("the baseline short spelling remains readable");
        let encoded = serde_json::to_string(&decoded).expect("decoded short form should serialize");
        assert!(encoded.contains(canonical), "{encoded}");
    }
}

#[cfg(feature = "json")]
#[test]
fn test_wire_preserves_supported_year_spellings() {
    for spelling in ["-0001", "0000", "9999"] {
        let input = format!(r#"{{"version":1,"value":{{"scalar":{{"datetime":"{spelling}-01-02T03:04:05"}}}}}}"#,);
        let decoded = ValueWireV1::decode_json_slice(input.as_bytes()).expect("supported year should decode");
        let encoded = serde_json::to_string(&decoded).expect("supported year should format");
        assert!(encoded.contains(&format!("\"datetime\":\"{spelling}-01-02T03:04:05\"")));
    }

    let expanded = r#"{"version":1,"value":{"scalar":{"date":"+10000-01-02"}}}"#;
    if Date::from_calendar_date(10_000, Month::January, 2).is_ok() {
        let decoded = ValueWireV1::decode_json_slice(expanded.as_bytes()).expect("large-dates spelling should decode");
        assert!(serde_json::to_string(&decoded).unwrap().contains("+10000-01-02"));
    } else {
        assert!(ValueWireV1::decode_json_slice(expanded.as_bytes()).is_err());
    }
}

#[cfg(feature = "json")]
#[test]
fn test_wire_rejects_leap_seconds_before_normalization() {
    for (tag, suffix) in [
        ("time", "01:02:60"),
        ("datetime", "2026-01-02T01:02:60"),
        ("instant", "2026-01-02T01:02:60Z"),
    ] {
        let input = format!(r#"{{"version":1,"value":{{"scalar":{{"{tag}":"{suffix}"}}}}}}"#,);
        assert!(
            ValueWireV1::decode_json_slice(input.as_bytes()).is_err(),
            "accepted {input}"
        );
    }
    let collection = br#"{"version":1,"value":{"collection":{"datetime":["2026-01-02T01:02:60"]}}}"#;
    assert!(ValueWireV1::decode_json_slice(collection).is_err());
}

#[test]
fn test_owned_and_borrowed_wire_writers_use_historical_precision() {
    let (time, _, _) = temporal_values();
    let scalar = ValueContainer::Scalar(Value::Time(time));
    let owned = ValueWireV1::try_from(scalar.clone()).expect("valid temporal scalar");
    let borrowed = ValueWireRefV1::try_from(&scalar).expect("valid borrowed temporal scalar");
    let payload = ValueWirePayloadRefV1::try_from(&scalar).expect("valid borrowed temporal payload");
    for encoded in [
        serde_json::to_value(owned).unwrap(),
        serde_json::to_value(borrowed).unwrap(),
        serde_json::to_value(payload).unwrap(),
    ] {
        assert!(encoded.to_string().contains("01:02:03.120"), "{encoded}");
    }

    let collection = ValueContainer::Collection(MultiValues::Time(vec![time]));
    let owned = ValueWireV1::try_from(collection.clone()).expect("valid owned collection");
    let borrowed = ValueWireRefV1::try_from(&collection).expect("valid borrowed collection");
    let payload = ValueWirePayloadV1::try_from(collection.clone()).expect("valid owned payload");
    let payload_ref = ValueWirePayloadRefV1::try_from(&collection).expect("valid borrowed payload");
    for encoded in [
        serde_json::to_value(owned).unwrap(),
        serde_json::to_value(borrowed).unwrap(),
        serde_json::to_value(payload).unwrap(),
        serde_json::to_value(payload_ref).unwrap(),
    ] {
        assert!(encoded.to_string().contains("01:02:03.120"), "{encoded}");
    }

    let named = NamedValue::new("clock", Value::Time(time));
    let restored: NamedValue = serde_json::from_slice(&serde_json::to_vec(&named).unwrap()).unwrap();
    assert_eq!(restored, named);
    let named = NamedMultiValues::new("clocks", MultiValues::Time(vec![time]));
    let restored: NamedMultiValues = serde_json::from_slice(&serde_json::to_vec(&named).unwrap()).unwrap();
    assert_eq!(restored, named);

    #[cfg(feature = "json")]
    {
        let input = br#"{"name":"clock","value":{"version":1,"value":{"scalar":{"time":"01:02:03.12"}}}}"#;
        let named = NamedValue::decode_json_slice(input).expect("short named scalar spelling should decode");
        assert!(
            String::from_utf8(named.to_json_vec().unwrap())
                .unwrap()
                .contains("01:02:03.120")
        );
        let input = br#"{"name":"clocks","value":{"version":1,"value":{"collection":{"time":["01:02:03.12"]}}}}"#;
        let named = NamedMultiValues::decode_json_slice(input).expect("short named collection spelling should decode");
        assert!(
            String::from_utf8(named.to_json_vec().unwrap())
                .unwrap()
                .contains("01:02:03.120")
        );
    }
}

#[cfg(feature = "json")]
#[test]
fn test_instant_wire_rejects_noncanonical_offsets_and_years() {
    for text in [
        "2026-01-02T01:02:03+00:00",
        "2026-01-02T01:02:03+01:00",
        "0000-01-01T00:00:00+01:00",
        "-0001-01-02T01:02:03Z",
        "+10000-01-02T01:02:03Z",
    ] {
        let input = format!(r#"{{"version":1,"value":{{"scalar":{{"instant":"{text}"}}}}}}"#,);
        assert!(
            ValueWireV1::decode_json_slice(input.as_bytes()).is_err(),
            "accepted {text}"
        );
    }
    let collection = br#"{"version":1,"value":{"collection":{"instant":["2026-01-02T01:02:03+01:00"]}}}"#;
    assert!(ValueWireV1::decode_json_slice(collection).is_err());
    let named_scalar =
        br#"{"name":"when","value":{"version":1,"value":{"scalar":{"instant":"2026-01-02T01:02:03+01:00"}}}}"#;
    assert!(NamedValue::decode_json_slice(named_scalar).is_err());
    let named_collection =
        br#"{"name":"when","value":{"version":1,"value":{"collection":{"instant":["2026-01-02T01:02:03+01:00"]}}}}"#;
    assert!(NamedMultiValues::decode_json_slice(named_collection).is_err());
    let direct_named_scalar =
        r#"{"name":"when","value":{"version":1,"value":{"scalar":{"instant":"2026-01-02T01:02:03+01:00"}}}}"#;
    assert!(serde_json::from_str::<NamedValue>(direct_named_scalar).is_err());
    let direct_named_collection =
        r#"{"name":"when","value":{"version":1,"value":{"collection":{"instant":["2026-01-02T01:02:03+01:00"]}}}}"#;
    assert!(serde_json::from_str::<NamedMultiValues>(direct_named_collection).is_err());
}

#[cfg(feature = "json")]
#[test]
fn test_instant_wire_rejects_boundary_offset_overflow_without_panicking() {
    for text in ["9999-12-31T23:59:59-23:59", "0000-01-01T00:00:00+23:59"] {
        let scalar = format!(r#"{{"version":1,"value":{{"scalar":{{"instant":"{text}"}}}}}}"#);
        let scalar_result = std::panic::catch_unwind(|| ValueWireV1::decode_json_slice(scalar.as_bytes()));
        assert!(scalar_result.is_ok(), "scalar input panicked for {text}");
        assert!(scalar_result.unwrap().is_err(), "accepted scalar input {text}");

        let collection = format!(r#"{{"version":1,"value":{{"collection":{{"instant":["{text}"]}}}}}}"#);
        let collection_result = std::panic::catch_unwind(|| ValueWireV1::decode_json_slice(collection.as_bytes()));
        assert!(collection_result.is_ok(), "collection input panicked for {text}");
        assert!(collection_result.unwrap().is_err(), "accepted collection input {text}");
    }
}

#[cfg(feature = "json")]
#[test]
fn test_wire_payload_seed_accepts_historical_fraction() {
    let input = r#"{"scalar":{"time":"01:02:03.120"}}"#;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let decoded = ValueWirePayloadV1Seed::new().deserialize(&mut deserializer);
    assert!(decoded.is_ok(), "historical payload should decode through its seed");

    let input = r#"{"version":1,"value":{"scalar":{"time":"01:02:03.12"}}}"#;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let decoded = ValueWireV1Seed::new().deserialize(&mut deserializer);
    assert!(
        decoded.is_ok(),
        "baseline short spelling should decode through envelope seed"
    );

    let input = r#"{"scalar":{"instant":"0000-01-01T00:00:00+01:00"}}"#;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let decoded = ValueWirePayloadV1Seed::new().deserialize(&mut deserializer);
    assert!(
        decoded.is_err(),
        "offset crossing the V1 year boundary returns an error"
    );
    let input = r#"{"scalar":{"instant":"2026-01-02T01:02:60Z"}}"#;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let decoded = ValueWirePayloadV1Seed::new().deserialize(&mut deserializer);
    assert!(decoded.is_err(), "direct seed rejects an unrepresentable leap second");
}

#[cfg(all(feature = "converter", feature = "json"))]
#[test]
fn test_natural_projection_preserves_historical_fraction_spelling() {
    let (time, datetime, instant) = temporal_values();
    assert_eq!(Value::Time(time).to_json_value().unwrap(), json!("01:02:03.120"));
    assert_eq!(
        Value::DateTime(datetime).to_json_value().unwrap(),
        json!("2026-01-02 01:02:03.120")
    );
    assert_eq!(
        Value::Instant(instant).to_json_value().unwrap(),
        json!("2026-01-02 01:02:03.120 UTC")
    );
    assert_eq!(
        MultiValues::Time(vec![time]).to_json_value().unwrap(),
        json!(["01:02:03.120"])
    );
    assert_eq!(
        ValueContainer::Collection(MultiValues::DateTime(vec![datetime]))
            .to_json_value()
            .unwrap(),
        json!(["2026-01-02 01:02:03.120"]),
    );
}

#[cfg(all(feature = "converter", feature = "json"))]
#[test]
fn test_temporal_projection_charges_the_final_rendered_text() {
    let time = Time::from_hms_milli(1, 2, 3, 120).expect("valid fraction");
    let (_, datetime, instant) = temporal_values();
    macro_rules! assert_exact_and_short_budget {
        ($value:expr, $expected:expr, $text:literal) => {{
            let value = $value;
            let expected = $expected;
            let text = $text;
            let exact = ConversionLimits::builder()
                .operation_limits(
                    ConversionOperationLimits::builder()
                        .max_output_bytes(text.len() as u64)
                        .build(),
                )
                .build();
            assert_eq!(
                value
                    .to_json_value_with(&qubit_datatype::ConversionPolicy::default(), &exact)
                    .unwrap(),
                expected
            );
            let short = ConversionLimits::builder()
                .operation_limits(
                    ConversionOperationLimits::builder()
                        .max_output_bytes(text.len() as u64 - 1)
                        .build(),
                )
                .build();
            assert!(
                value
                    .to_json_value_with(&qubit_datatype::ConversionPolicy::default(), &short)
                    .is_err()
            );
        }};
    }

    assert_exact_and_short_budget!(Value::Time(time), json!("01:02:03.120"), "01:02:03.120");
    assert_exact_and_short_budget!(MultiValues::Time(vec![time]), json!(["01:02:03.120"]), "01:02:03.120");
    assert_exact_and_short_budget!(
        ValueContainer::Scalar(Value::Time(time)),
        json!("01:02:03.120"),
        "01:02:03.120"
    );
    assert_exact_and_short_budget!(
        Value::DateTime(datetime),
        json!("2026-01-02 01:02:03.120"),
        "2026-01-02 01:02:03.120"
    );
    assert_exact_and_short_budget!(
        MultiValues::Instant(vec![instant]),
        json!(["2026-01-02 01:02:03.120 UTC"]),
        "2026-01-02 01:02:03.120 UTC"
    );
    assert_exact_and_short_budget!(
        ValueContainer::Collection(MultiValues::DateTime(vec![datetime])),
        json!(["2026-01-02 01:02:03.120"]),
        "2026-01-02 01:02:03.120"
    );

    let collection = MultiValues::Time(vec![time, time]);
    let limits = ConversionLimits::builder()
        .operation_limits(ConversionOperationLimits::builder().max_output_bytes(23).build())
        .build();
    let error = collection
        .to_json_value_with(&qubit_datatype::ConversionPolicy::default(), &limits)
        .expect_err("the output budget rejects the second temporal item");
    let qubit_value::ValueError::JsonProjectionLimit { source_index, .. } = error else {
        panic!("expected a structured output budget error");
    };
    assert_eq!(source_index, Some(1));
}

#[cfg(all(feature = "converter", feature = "json"))]
#[test]
fn test_natural_projection_accepts_extended_runtime_years() {
    let negative_date =
        Date::from_calendar_date(-1, Month::January, 2).expect("negative year is in the default domain");
    let negative_datetime = PrimitiveDateTime::new(negative_date, Time::MIDNIGHT);
    let negative_instant: UtcDateTime = negative_datetime.assume_utc().into();
    assert_eq!(
        Value::DateTime(negative_datetime).to_json_value().unwrap(),
        json!("-0001-01-02 00:00:00")
    );
    assert_eq!(
        Value::Instant(negative_instant).to_json_value().unwrap(),
        json!("-0001-01-02 00:00:00 UTC")
    );

    #[cfg(feature = "large-dates")]
    {
        let date = Date::from_calendar_date(10_000, Month::January, 2)
            .expect("large-dates explicitly enables the expanded runtime date domain");
        let date_container = ValueContainer::Scalar(Value::Date(date));
        let date_wire = ValueWireV1::try_from(date_container).expect("large date has a V1 value");
        let encoded_date =
            serde_json::to_string(&date_wire).expect("large date Wire encoding succeeds");
        assert!(encoded_date.contains("+10000-01-02"), "{encoded_date}");
        let decoded_date = ValueWireV1::decode_json_slice(encoded_date.as_bytes())
            .expect("large date Wire decoding succeeds");
        assert_eq!(decoded_date, date_wire);

        let datetime = PrimitiveDateTime::new(date, Time::MIDNIGHT);
        let instant: UtcDateTime = datetime.assume_utc().into();
        assert_eq!(
            Value::DateTime(datetime).to_json_value().unwrap(),
            json!("+10000-01-02 00:00:00")
        );
        assert_eq!(
            Value::Instant(instant).to_json_value().unwrap(),
            json!("+10000-01-02 00:00:00 UTC")
        );
    }

    #[cfg(not(feature = "large-dates"))]
    {
        assert!(
            Date::from_calendar_date(10_000, Month::January, 2).is_err(),
            "the default date domain must reject year 10000"
        );
        let expanded_date_text =
            r#"{"version":1,"value":{"scalar":{"date":"+10000-01-02"}}}"#;
        assert!(
            ValueWireV1::decode_json_slice(expanded_date_text.as_bytes()).is_err(),
            "the default date domain must reject an expanded Wire date"
        );
    }
}

#[cfg(feature = "json")]
#[test]
fn test_wire_date_accepts_the_active_date_domain_boundaries() {
    for date in [Date::MIN, Date::MAX] {
        let wire = ValueWireV1::try_from(ValueContainer::Scalar(Value::Date(date)))
            .expect("runtime date boundary has a V1 representation");
        let encoded = serde_json::to_string(&wire).expect("date boundary encodes");
        let decoded = ValueWireV1::decode_json_slice(encoded.as_bytes())
            .expect("active date-domain boundary decodes");
        assert_eq!(decoded, wire, "{encoded}");
    }

    let expanded_instant =
        r#"{"version":1,"value":{"scalar":{"instant":"+10000-01-02T00:00:00Z"}}}"#;
    assert!(
        ValueWireV1::decode_json_slice(expanded_instant.as_bytes()).is_err(),
        "Wire Instant retains its independent four-digit UTC-year limit"
    );
}
