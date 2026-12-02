// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Canonical Serde payload adapters for value variants.

#[cfg(feature = "time")]
use ::time::Date as TimeDate;
#[cfg(feature = "time")]
use ::time::OffsetDateTime as TimeOffsetDateTime;
#[cfg(feature = "time")]
use ::time::PrimitiveDateTime as TimePrimitiveDateTime;
#[cfg(feature = "time")]
use ::time::Time as TimeOfDay;
#[cfg(feature = "time")]
use ::time::UtcDateTime as TimeUtcDateTime;
#[cfg(feature = "time")]
use ::time::format_description::well_known::Rfc3339 as TimeRfc3339;
#[cfg(feature = "time")]
use ::time::macros::format_description as time_format_description;
#[cfg(feature = "url")]
use ::url::Url;
#[cfg(any(feature = "time", feature = "url"))]
use serde::Deserialize;
#[cfg(any(feature = "time", feature = "url"))]
use serde::Deserializer;
#[cfg(feature = "time")]
use serde::Serializer;
#[cfg(any(feature = "time", feature = "url"))]
use serde::de::Error as _;
#[cfg(feature = "time")]
use serde::ser::Error as _;

#[cfg(feature = "big-decimal")]
use self::internal::BigDecimalPayload;
use self::internal::DurationPayload;
#[cfg(any(feature = "time", feature = "url"))]
use self::internal::ValidatedSequenceVisitor;
#[cfg(feature = "time")]
use crate::ValueWireEncodeError;

/// Validates the UTC year accepted by the V1 instant representation.
///
/// # Parameters
///
/// * `year` - UTC calendar year to validate.
///
/// # Returns
///
/// `Ok(())` when `year` is within the inclusive four-digit range.
///
/// # Errors
///
/// Returns [`crate::ValueWireEncodeError::InstantYearOutOfRange`] when `year`
/// is outside `0..=9999`.
#[cfg(feature = "time")]
#[inline]
pub(crate) fn validate_instant_year(year: i32) -> Result<(), ValueWireEncodeError> {
    if (0..=9999).contains(&year) {
        Ok(())
    } else {
        Err(ValueWireEncodeError::InstantYearOutOfRange { year })
    }
}

/// Parses RFC 3339 instants without allowing UTC normalization to cross the
/// four-digit wire-year boundary inside the time crate.
///
/// # Parameters
///
/// * `input` - RFC 3339 timestamp text to parse.
///
/// # Returns
///
/// The normalized UTC instant when it falls within the supported wire years.
///
/// # Errors
///
/// Returns a diagnostic for malformed, out-of-range, or leap-second input.
#[cfg(feature = "time")]
fn parse_instant(input: &str) -> Result<TimeUtcDateTime, String> {
    reject_leap_second(input, 17)?;
    if instant_offset_crosses_wire_year(input) {
        return Err("instant is outside the UTC range".to_owned());
    }
    let parsed =
        TimeOffsetDateTime::parse(input, &TimeRfc3339).map_err(|error| error.to_string())?;
    let utc = parsed
        .checked_to_utc()
        .ok_or_else(|| "instant is outside the UTC range".to_owned())?;
    validate_instant_year(utc.year()).map_err(|error| error.to_string())?;
    Ok(utc)
}

/// Detects only numeric-offset values that cross the supported UTC year range.
///
/// # Parameters
///
/// * `input` - RFC 3339 timestamp text to inspect.
///
/// # Returns
///
/// `true` only when the local timestamp and numeric offset cross UTC year 0
/// or 9999.
#[cfg(feature = "time")]
fn instant_offset_crosses_wire_year(input: &str) -> bool {
    let lower_boundary = input.get(..10) == Some("0000-01-01");
    let upper_boundary = input.get(..10) == Some("9999-12-31");
    if !lower_boundary && !upper_boundary {
        return false;
    }
    let bytes = input.as_bytes();
    if bytes.get(10) != Some(&b'T') || bytes.get(13) != Some(&b':') || bytes.get(16) != Some(&b':') {
        return false;
    }
    let Some(offset_start) = input.len().checked_sub(6) else {
        return false;
    };
    if bytes.get(offset_start) != Some(&b'+') && bytes.get(offset_start) != Some(&b'-') {
        return false;
    }
    if bytes.get(offset_start + 3) != Some(&b':') {
        return false;
    }
    let component = |range: std::ops::Range<usize>| input.get(range)?.parse::<u32>().ok();
    let (Some(hour), Some(minute), Some(second)) = (component(11..13), component(14..16), component(17..19)) else {
        return false;
    };
    let (Some(offset_hour), Some(offset_minute)) = (
        component(offset_start + 1..offset_start + 3),
        component(offset_start + 4..input.len()),
    ) else {
        return false;
    };
    // Malformed fields are left to OffsetDateTime::parse; preflight only makes
    // a decision for a syntactically plausible timestamp and offset.
    if hour > 23 || minute > 59 || second > 59 || offset_hour > 23 || offset_minute > 59 {
        return false;
    }
    let local_seconds = hour * 3_600 + minute * 60 + second;
    let offset_seconds = offset_hour * 3_600 + offset_minute * 60;
    match (lower_boundary, bytes.get(offset_start)) {
        (true, Some(b'+')) => local_seconds < offset_seconds,
        (false, Some(b'-')) => local_seconds + offset_seconds >= 86_400,
        _ => false,
    }
}

pub(crate) use crate::finite_float::float32;
pub(crate) use crate::finite_float::float32_vec;
pub(crate) use crate::finite_float::float64;
pub(crate) use crate::finite_float::float64_vec;
pub(crate) use crate::wide_integer::int128;
pub(crate) use crate::wide_integer::int128_vec;
pub(crate) use crate::wide_integer::uint128;
pub(crate) use crate::wide_integer::uint128_vec;

/// Canonical scalar string-map payload adapter.
pub(crate) mod string_map;
/// Canonical string-map collection payload adapter.
pub(crate) mod string_map_vec;

/// Serializes JSON values by recursively ordering every object key.
#[cfg(feature = "json")]
pub(crate) mod json;

/// Serializes JSON collections by recursively ordering every object key.
#[cfg(feature = "json")]
pub(crate) mod json_vec;

/// Shared canonical decimal string conversions.
#[cfg(feature = "big-integer")]
mod decimal;

/// Private payload validation and representation types.
mod internal;

/// Largest decimal exponent magnitude accepted by the V1 wire format.
#[cfg(feature = "big-decimal")]
pub(crate) const MAX_BIG_DECIMAL_ABSOLUTE_SCALE: i64 = 150_000;

/// Returns whether a decimal exponent is representable by the bounded V1
/// format.
///
/// # Parameters
///
/// * `scale` - Signed decimal scale to compare with the V1 bound.
///
/// # Returns
///
/// `true` when the absolute scale is within the inclusive V1 limit.
#[must_use]
#[cfg(feature = "big-decimal")]
#[inline(always)]
pub(crate) const fn is_valid_big_decimal_scale(scale: i64) -> bool {
    scale.unsigned_abs() <= MAX_BIG_DECIMAL_ABSOLUTE_SCALE as u64
}

/// Deserializes a scalar string only when it is already in canonical form.
///
/// # Type Parameters
///
/// * `D` - Source deserializer type.
/// * `T` - Decoded value type.
/// * `P` - Parser type.
/// * `F` - Canonical formatter type.
///
/// # Parameters
///
/// * `deserializer` - Source deserializer.
/// * `parse` - Parser converting source text into `T`.
/// * `format` - Formatter reproducing canonical text from `T`.
///
/// # Returns
///
/// The decoded value when its input text is canonical.
///
/// # Errors
///
/// Returns `D::Error` for deserialization, parsing, or non-canonical text.
#[cfg(feature = "url")]
fn deserialize_canonical<'de, D, T, P, F>(deserializer: D, parse: P, format: F) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    P: FnOnce(&str) -> Result<T, String>,
    F: FnOnce(&T) -> String,
{
    let input = String::deserialize(deserializer)?;
    let value = parse(&input).map_err(D::Error::custom)?;
    if format(&value) != input {
        return Err(D::Error::custom("non-canonical V1 string payload"));
    }
    Ok(value)
}

/// Deserializes canonical string collection payloads.
///
/// # Type Parameters
///
/// * `D` - Source deserializer type.
/// * `T` - Decoded element type.
/// * `P` - Parser type.
/// * `F` - Canonical formatter type.
///
/// # Parameters
///
/// * `deserializer` - Source deserializer.
/// * `parse` - Parser converting each source string into `T`.
/// * `format` - Formatter reproducing canonical text from `T`.
///
/// # Returns
///
/// Decoded elements in their source order.
///
/// # Errors
///
/// Returns `D::Error` for deserialization, parsing, or non-canonical text.
#[cfg(feature = "url")]
fn deserialize_canonical_vec<'de, D, T, P, F>(deserializer: D, parse: P, format: F) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    P: Fn(&str) -> Result<T, String>,
    F: Fn(&T) -> String,
{
    ValidatedSequenceVisitor::<String, T, _>::new(|input: String| {
        let value = parse(&input)?;
        if format(&value) != input {
            return Err("non-canonical V1 string payload".to_owned());
        }
        Ok(value)
    })
    .deserialize(deserializer)
}

/// Decodes a temporal string and accepts its canonical or known baseline
/// spelling.
///
/// # Type Parameters
///
/// * `'de` - Lifetime of the deserializer input.
/// * `D` - Deserializer implementation.
/// * `T` - Runtime temporal value type.
/// * `P` - Parser callback type.
/// * `F` - Canonical formatter callback type.
/// * `A` - Baseline formatter callback type.
///
/// # Parameters
///
/// * `deserializer` - Source of the temporal string.
/// * `parse` - Converts the source text into its runtime value.
/// * `format` - Produces the canonical V1 text for the decoded value.
/// * `alternate` - Produces the accepted baseline text for the decoded value.
///
/// # Returns
///
/// The parsed temporal value.
///
/// # Errors
///
/// Returns the deserializer error when parsing or canonical validation fails.
#[cfg(feature = "time")]
fn deserialize_temporal<'de, D, T, P, F, A>(deserializer: D, parse: P, format: F, alternate: A) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    P: FnOnce(&str) -> Result<T, String>,
    F: FnOnce(&T) -> Result<String, String>,
    A: FnOnce(&T) -> Result<String, String>,
{
    let input = String::deserialize(deserializer)?;
    let value = parse(&input).map_err(D::Error::custom)?;
    if format(&value).map_err(D::Error::custom)? != input && alternate(&value).map_err(D::Error::custom)? != input {
        return Err(D::Error::custom("non-canonical V1 string payload"));
    }
    Ok(value)
}

/// Decodes a sequence of temporal strings with canonical or baseline
/// validation.
///
/// # Type Parameters
///
/// * `'de` - Lifetime of the deserializer input.
/// * `D` - Deserializer implementation.
/// * `T` - Runtime temporal value type.
/// * `P` - Parser callback type.
/// * `F` - Canonical formatter callback type.
/// * `A` - Baseline formatter callback type.
///
/// # Parameters
///
/// * `deserializer` - Source of the temporal string sequence.
/// * `parse` - Converts each source string into its runtime value.
/// * `format` - Produces canonical V1 text for each decoded value.
/// * `alternate` - Produces accepted baseline text for each decoded value.
///
/// # Returns
///
/// The decoded temporal values in source order.
///
/// # Errors
///
/// Returns a deserializer error when any string cannot be parsed or validated.
#[cfg(feature = "time")]
fn deserialize_temporal_vec<'de, D, T, P, F, A>(
    deserializer: D,
    parse: P,
    format: F,
    alternate: A,
) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    P: Fn(&str) -> Result<T, String>,
    F: Fn(&T) -> Result<String, String>,
    A: Fn(&T) -> Result<String, String>,
{
    ValidatedSequenceVisitor::<String, T, _>::new(|input: String| {
        let value = parse(&input)?;
        if format(&value)? != input && alternate(&value)? != input {
            return Err("non-canonical V1 string payload".to_owned());
        }
        Ok(value)
    })
    .deserialize(deserializer)
}

/// Serializes one temporal value as its canonical V1 string.
///
/// # Type Parameters
///
/// * `S` - Serializer implementation.
/// * `T` - Runtime temporal value type.
/// * `F` - Canonical formatter callback type.
///
/// # Parameters
///
/// * `value` - Temporal value to serialize.
/// * `serializer` - Destination serializer.
/// * `format` - Produces canonical V1 text for the value.
///
/// # Returns
///
/// The serializer's success value.
///
/// # Errors
///
/// Returns a serialization error if formatting or serialization fails.
#[cfg(feature = "time")]
fn serialize_temporal<S, T, F>(value: &T, serializer: S, format: F) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: FnOnce(&T) -> Result<String, String>,
{
    serializer.serialize_str(&format(value).map_err(S::Error::custom)?)
}

/// Serializes temporal values as a sequence of canonical V1 strings.
///
/// # Type Parameters
///
/// * `S` - Serializer implementation.
/// * `T` - Runtime temporal value type.
/// * `F` - Canonical formatter callback type.
///
/// # Parameters
///
/// * `values` - Temporal values to serialize in order.
/// * `serializer` - Destination sequence serializer.
/// * `format` - Produces canonical V1 text for each value.
///
/// # Returns
///
/// The serializer's success value.
///
/// # Errors
///
/// Returns a serialization error if formatting or sequence serialization fails.
#[cfg(feature = "time")]
fn serialize_temporal_vec<S, T, F>(values: &[T], serializer: S, format: F) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: Fn(&T) -> Result<String, String>,
{
    use serde::ser::SerializeSeq;
    let mut sequence = serializer.serialize_seq(Some(values.len()))?;
    for value in values {
        sequence.serialize_element(&format(value).map_err(S::Error::custom)?)?;
    }
    sequence.end()
}

/// Rejects a seconds field that the runtime cannot represent as a leap second.
///
/// # Parameters
///
/// * `input` - Temporal text being parsed.
/// * `second_start` - Byte offset of the two-digit seconds field.
///
/// # Returns
///
/// `Ok(())` when the field is not `60`.
///
/// # Errors
///
/// Returns a diagnostic when the input contains a leap second.
#[cfg(feature = "time")]
fn reject_leap_second(input: &str, second_start: usize) -> Result<(), String> {
    if input.as_bytes().get(second_start..second_start + 2) == Some(b"60") {
        Err("leap seconds are not representable by the time runtime".to_owned())
    } else {
        Ok(())
    }
}

/// Defines canonical scalar and vector wire adapters for one time type.
#[cfg(feature = "time")]
macro_rules! define_time_wire {
    ($scalar:ident, $vector:ident, [$($import:path),+], $type:ty, $parse:expr, $format:expr, $alternate:expr $(, $validation_error:path => $validate:expr)?) => {
        /// Canonical scalar wire adapter generated for one time type.
        pub(crate) mod $scalar {
            $(use $import;)+
            use serde::Deserializer;
            use serde::Serializer;
            $(use $validation_error as _;)?

            /// Serializes the time value through the crate-owned V1 format.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `value` - time value to serialize.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when serialization fails.
            #[inline]
            pub(crate) fn serialize<S>(value: &$type, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                $(
                    {
                        ($validate)(value).map_err(S::Error::custom)?;
                    }
                )?
                super::serialize_temporal(value, serializer, $format)
            }

            /// Deserializes the time value from its historical or migration V1 format.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// The decoded time value.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for malformed or non-canonical input.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<$type, D::Error>
            where
                D: Deserializer<'de>,
            {
                super::deserialize_temporal(deserializer, $parse, $format, $alternate)
            }
        }

        /// Canonical collection wire adapter generated for one time type.
        pub(crate) mod $vector {
            $(use $import;)+
            use serde::Deserializer;
            use serde::Serializer;
            $(use $validation_error as _;)?

            /// Serializes time values through the crate-owned V1 format.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `values` - time values to serialize in order.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's sequence result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when sequence serialization fails.
            pub(crate) fn serialize<S>(values: &[$type], serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                $(
                    {
                        for value in values {
                            ($validate)(value).map_err(S::Error::custom)?;
                        }
                    }
                )?
                super::serialize_temporal_vec(values, serializer, $format)
            }

            /// Deserializes time values from their historical or migration V1 format.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// Decoded time values in source order.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for malformed or non-canonical input.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<$type>, D::Error>
            where
                D: Deserializer<'de>,
            {
                super::deserialize_temporal_vec(deserializer, $parse, $format, $alternate)
            }
        }
    };
}

#[cfg(feature = "time")]
define_time_wire!(
    date,
    date_vec,
    [super::TimeDate],
    TimeDate,
    |input| {
        TimeDate::parse(
            input,
            &super::time_format_description!("[year]-[month]-[day]"),
        )
        .map_err(|error| error.to_string())
    },
    |value: &TimeDate| super::format_wire_date(value),
    |value: &TimeDate| super::format_wire_date(value)
);

#[cfg(feature = "time")]
define_time_wire!(
    time,
    time_vec,
    [super::TimeOfDay],
    TimeOfDay,
    |input| {
        super::reject_leap_second(input, 6)?;
        TimeOfDay::parse(
            input,
            &super::time_format_description!(
                "[hour padding:zero]:[minute]:[second][optional [.[subsecond]]]"
            ),
        )
        .map_err(|error| error.to_string())
    },
    |value: &TimeOfDay| super::format_wire_time(value),
    |value: &TimeOfDay| super::format_short_time(value)
);

#[cfg(feature = "time")]
define_time_wire!(
    datetime,
    datetime_vec,
    [super::TimePrimitiveDateTime],
    TimePrimitiveDateTime,
    |input| {
        super::reject_leap_second(input, 17)?;
        TimePrimitiveDateTime::parse(
            input,
            &super::time_format_description!(
                "[year]-[month]-[day]T[hour padding:zero]:[minute]:[second][optional [.[subsecond]]]"
            ),
        )
        .map_err(|error| error.to_string())
    },
    |value: &TimePrimitiveDateTime| super::format_wire_datetime(value),
    |value: &TimePrimitiveDateTime| super::format_short_datetime(value)
);

/// Selects the canonical fractional precision for a nanosecond value.
///
/// # Parameters
///
/// * `nanosecond` - Nanoseconds within the current second.
///
/// # Returns
///
/// `None` for an integral second, otherwise the smallest exact precision of 3,
/// 6, or 9 digits.
#[cfg(feature = "time")]
pub(crate) fn fractional_digits(nanosecond: u32) -> Option<u8> {
    if nanosecond == 0 {
        None
    } else if nanosecond.is_multiple_of(1_000_000) {
        Some(3)
    } else if nanosecond.is_multiple_of(1_000) {
        Some(6)
    } else {
        Some(9)
    }
}

/// Formats a time payload using the Wire V1 canonical representation.
///
/// # Parameters
///
/// * `value` - Time value to format.
///
/// # Returns
///
/// The canonical time text.
///
/// # Errors
///
/// Returns the formatter error when the runtime value cannot be formatted.
#[cfg(feature = "time")]
pub(crate) fn format_wire_time(value: &TimeOfDay) -> Result<String, String> {
    let description = match fractional_digits(value.nanosecond()) {
        None => time_format_description!("[hour padding:zero]:[minute]:[second]"),
        Some(3) => {
            time_format_description!("[hour padding:zero]:[minute]:[second].[subsecond digits:3]")
        }
        Some(6) => {
            time_format_description!("[hour padding:zero]:[minute]:[second].[subsecond digits:6]")
        }
        _ => time_format_description!("[hour padding:zero]:[minute]:[second].[subsecond digits:9]"),
    };
    value.format(&description).map_err(|error| error.to_string())
}

/// Formats a time using the baseline runtime's shortest exact fractional
/// spelling.
///
/// # Parameters
///
/// * `value` - Time value to format.
///
/// # Returns
///
/// The shortest exact time text.
///
/// # Errors
///
/// Returns the formatter error if the runtime cannot represent the text.
#[cfg(feature = "time")]
fn format_short_time(value: &TimeOfDay) -> Result<String, String> {
    if value.nanosecond() == 0 {
        return format_wire_time(value);
    }
    value
        .format(&time_format_description!(
            "[hour padding:zero]:[minute]:[second][optional [.[subsecond]]]"
        ))
        .map_err(|error| error.to_string())
}

/// Formats a date payload using the Wire V1 canonical representation.
///
/// # Parameters
///
/// * `value` - Date value to format.
///
/// # Returns
///
/// The canonical date text.
///
/// # Errors
///
/// Returns the formatter error when the runtime value cannot be formatted.
#[cfg(feature = "time")]
pub(crate) fn format_wire_date(value: &TimeDate) -> Result<String, String> {
    value
        .format(&time_format_description!("[year]-[month]-[day]"))
        .map_err(|error| error.to_string())
}

/// Formats a local date-time payload using the Wire V1 canonical
/// representation.
///
/// # Parameters
///
/// * `value` - Local date-time value to format.
///
/// # Returns
///
/// The canonical date-time text.
///
/// # Errors
///
/// Returns the formatter error when the runtime value cannot be formatted.
#[cfg(feature = "time")]
pub(crate) fn format_wire_datetime(value: &TimePrimitiveDateTime) -> Result<String, String> {
    let description = match fractional_digits(value.nanosecond()) {
        None => {
            time_format_description!("[year]-[month]-[day]T[hour padding:zero]:[minute]:[second]")
        }
        Some(3) => time_format_description!(
            "[year]-[month]-[day]T[hour padding:zero]:[minute]:[second].[subsecond digits:3]"
        ),
        Some(6) => time_format_description!(
            "[year]-[month]-[day]T[hour padding:zero]:[minute]:[second].[subsecond digits:6]"
        ),
        _ => time_format_description!(
            "[year]-[month]-[day]T[hour padding:zero]:[minute]:[second].[subsecond digits:9]"
        ),
    };
    value.format(&description).map_err(|error| error.to_string())
}

/// Formats a local date-time using the baseline runtime's shortest exact
/// spelling.
///
/// # Parameters
///
/// * `value` - Local date-time value to format.
///
/// # Returns
///
/// The shortest exact date-time text.
///
/// # Errors
///
/// Returns the formatter error if the runtime cannot represent the text.
#[cfg(feature = "time")]
fn format_short_datetime(value: &TimePrimitiveDateTime) -> Result<String, String> {
    if value.nanosecond() == 0 {
        return format_wire_datetime(value);
    }
    value
        .format(&time_format_description!(
            "[year]-[month]-[day]T[hour padding:zero]:[minute]:[second][optional [.[subsecond]]]"
        ))
        .map_err(|error| error.to_string())
}

/// Formats a UTC instant payload as RFC 3339 text for Wire V1.
///
/// # Parameters
///
/// * `value` - UTC instant value to format.
///
/// # Returns
///
/// The canonical UTC text.
///
/// # Errors
///
/// Returns the formatter error when the runtime value cannot be formatted.
#[cfg(feature = "time")]
pub(crate) fn format_wire_instant(value: &TimeUtcDateTime) -> Result<String, String> {
    let datetime = TimePrimitiveDateTime::new(value.date(), value.time());
    Ok(format_wire_datetime(&datetime)? + "Z")
}

/// Formats a UTC instant using the baseline runtime's shortest exact spelling.
///
/// # Parameters
///
/// * `value` - UTC instant value to format.
///
/// # Returns
///
/// The shortest exact UTC text.
///
/// # Errors
///
/// Returns the formatter error if the runtime cannot represent the text.
#[cfg(feature = "time")]
fn format_short_instant(value: &TimeUtcDateTime) -> Result<String, String> {
    format_short_datetime(&TimePrimitiveDateTime::new(value.date(), value.time()))
        .map(|text| text + "Z")
}

#[cfg(feature = "time")]
define_time_wire!(
    instant,
    instant_vec,
    [super::TimeUtcDateTime],
    TimeUtcDateTime,
    super::parse_instant,
    |value: &TimeUtcDateTime| super::format_wire_instant(value),
    |value: &TimeUtcDateTime| super::format_short_instant(value),
    serde::ser::Error => |value: &TimeUtcDateTime| {
        crate::wire::validate_instant_year(value.year())
    }
);

/// Defines canonical scalar and vector wire adapters for URL values.
#[cfg(feature = "url")]
macro_rules! define_url_wire {
    () => {
        /// Canonical scalar URL wire adapter.
        pub(crate) mod url {
            use serde::Deserializer;
            use serde::Serializer;

            use super::Url;

            /// Serializes a URL through its canonical normalized string.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `value` - Parsed URL to serialize.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when serialization fails.
            #[inline]
            pub(crate) fn serialize<S>(value: &Url, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.serialize_str(value.as_str())
            }

            /// Deserializes only a canonical normalized URL string.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// The parsed canonical URL.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for invalid or non-canonical URL text.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Url, D::Error>
            where
                D: Deserializer<'de>,
            {
                super::deserialize_canonical(
                    deserializer,
                    |input| Url::parse(input).map_err(|error| error.to_string()),
                    |value: &Url| value.as_str().to_owned(),
                )
            }
        }

        /// Canonical URL collection wire adapter.
        pub(crate) mod url_vec {
            use serde::Deserializer;
            use serde::Serializer;

            use super::Url;

            /// Serializes URLs through their canonical normalized strings.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `values` - Parsed URLs to serialize in order.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's sequence result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when sequence serialization fails.
            #[inline]
            pub(crate) fn serialize<S>(values: &[Url], serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.collect_seq(values.iter().map(|value| value.as_str()))
            }

            /// Deserializes only canonical normalized URL strings.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// Parsed canonical URLs in source order.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for invalid or non-canonical URL text.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<Url>, D::Error>
            where
                D: Deserializer<'de>,
            {
                super::deserialize_canonical_vec(
                    deserializer,
                    |input| Url::parse(input).map_err(|error| error.to_string()),
                    |value: &Url| value.as_str().to_owned(),
                )
            }
        }
    };
}

#[cfg(feature = "url")]
define_url_wire!();

/// Defines canonical scalar and vector wire adapters for a decimal-backed type.
#[cfg(feature = "big-integer")]
macro_rules! define_decimal_serde {
    ($scalar_module:ident, $vector_module:ident, $type:ident) => {
        /// Canonical scalar wire adapter generated for one decimal-backed type.
        pub(crate) mod $scalar_module {
            use num_bigint::$type;
            use serde::Deserializer;
            use serde::Serializer;

            use super::decimal;

            /// Serializes a decimal value as a canonical decimal string.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `value` - Decimal-backed value to serialize.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when serialization fails.
            #[inline]
            pub(crate) fn serialize<S>(value: &$type, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                decimal::serialize(value, serializer)
            }

            /// Deserializes a decimal value from a canonical decimal string.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// The decoded decimal-backed value.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for malformed or non-canonical input.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<$type, D::Error>
            where
                D: Deserializer<'de>,
            {
                decimal::deserialize(deserializer)
            }
        }

        /// Canonical collection wire adapter generated for one decimal-backed type.
        pub(crate) mod $vector_module {
            use num_bigint::$type;
            use serde::Deserializer;
            use serde::Serializer;

            use super::decimal;

            /// Serializes decimal values as canonical decimal strings.
            ///
            /// # Type Parameters
            ///
            /// * `S` - Destination serializer type.
            ///
            /// # Parameters
            ///
            /// * `values` - Decimal-backed values to serialize in order.
            /// * `serializer` - Destination serializer.
            ///
            /// # Returns
            ///
            /// The destination serializer's sequence result.
            ///
            /// # Errors
            ///
            /// Returns `S::Error` when sequence serialization fails.
            #[inline]
            pub(crate) fn serialize<S>(values: &[$type], serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                decimal::serialize_vec(values, serializer)
            }

            /// Deserializes decimal values from canonical decimal strings.
            ///
            /// # Type Parameters
            ///
            /// * `D` - Source deserializer type.
            ///
            /// # Parameters
            ///
            /// * `deserializer` - Source deserializer.
            ///
            /// # Returns
            ///
            /// Decoded decimal-backed values in source order.
            ///
            /// # Errors
            ///
            /// Returns `D::Error` for malformed or non-canonical input.
            #[inline]
            pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<$type>, D::Error>
            where
                D: Deserializer<'de>,
            {
                decimal::deserialize_vec(deserializer)
            }
        }
    };
}

#[cfg(feature = "big-integer")]
define_decimal_serde!(big_integer, big_integer_vec, BigInt);

/// Canonical arbitrary-precision decimal scalar payload adapter.
#[cfg(feature = "big-decimal")]
pub(crate) mod big_decimal {
    use bigdecimal::BigDecimal;
    use serde::Deserialize;
    use serde::Deserializer;
    use serde::Serialize;
    use serde::Serializer;
    use serde::de::Error as _;
    use serde::ser::Error as _;

    use super::BigDecimalPayload;

    /// Serializes a decimal as an exact `{ coefficient, scale }` payload.
    ///
    /// # Type Parameters
    ///
    /// * `S` - Destination serializer type.
    ///
    /// # Parameters
    ///
    /// * `value` - Decimal value to serialize exactly.
    /// * `serializer` - Destination serializer.
    ///
    /// # Returns
    ///
    /// The destination serializer's result.
    ///
    /// # Errors
    ///
    /// Returns `S::Error` when the scale is out of range or serialization
    /// fails.
    #[inline]
    pub(crate) fn serialize<S>(value: &BigDecimal, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        BigDecimalPayload::try_from(value)
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }

    /// Deserializes and validates an exact decimal payload.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Source deserializer type.
    ///
    /// # Parameters
    ///
    /// * `deserializer` - Source deserializer.
    ///
    /// # Returns
    ///
    /// The exact decoded decimal value.
    ///
    /// # Errors
    ///
    /// Returns `D::Error` for malformed payloads or invalid decimal scales.
    #[inline]
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<BigDecimal, D::Error>
    where
        D: Deserializer<'de>,
    {
        BigDecimalPayload::deserialize(deserializer)?
            .try_into()
            .map_err(D::Error::custom)
    }
}

/// Canonical arbitrary-precision decimal collection payload adapter.
#[cfg(feature = "big-decimal")]
pub(crate) mod big_decimal_vec {
    use bigdecimal::BigDecimal;
    use serde::Deserializer;
    use serde::Serializer;
    use serde::ser::Error as _;
    use serde::ser::SerializeSeq;

    use super::BigDecimalPayload;
    use super::internal::ValidatedSequenceVisitor;

    /// Serializes decimals as exact `{ coefficient, scale }` payloads.
    ///
    /// # Type Parameters
    ///
    /// * `S` - Destination serializer type.
    ///
    /// # Parameters
    ///
    /// * `values` - Decimal values to serialize in order.
    /// * `serializer` - Destination serializer.
    ///
    /// # Returns
    ///
    /// The destination serializer's sequence result.
    ///
    /// # Errors
    ///
    /// Returns `S::Error` for an out-of-range scale or serialization failure.
    pub(crate) fn serialize<S>(values: &[BigDecimal], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut sequence = serializer.serialize_seq(Some(values.len()))?;
        for value in values {
            let payload = BigDecimalPayload::try_from(value).map_err(S::Error::custom)?;
            sequence.serialize_element(&payload)?;
        }
        sequence.end()
    }

    /// Deserializes and validates exact decimal payloads.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Source deserializer type.
    ///
    /// # Parameters
    ///
    /// * `deserializer` - Source deserializer.
    ///
    /// # Returns
    ///
    /// Exact decoded decimal values in source order.
    ///
    /// # Errors
    ///
    /// Returns `D::Error` for malformed payloads or invalid decimal scales.
    #[inline]
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<BigDecimal>, D::Error>
    where
        D: Deserializer<'de>,
    {
        ValidatedSequenceVisitor::<BigDecimalPayload, BigDecimal, _>::new(|value: BigDecimalPayload| {
            value.try_into().map_err(str::to_owned)
        })
        .deserialize(deserializer)
    }
}

/// Canonical scalar duration payload adapter.
pub(crate) mod duration {
    use std::time::Duration;

    use serde::Deserialize;
    use serde::Deserializer;
    use serde::Serialize;
    use serde::Serializer;
    use serde::de::Error as _;

    use super::DurationPayload;

    /// Serializes a duration as `{ secs, nanos }`.
    ///
    /// # Type Parameters
    ///
    /// * `S` - Destination serializer type.
    ///
    /// # Parameters
    ///
    /// * `value` - Duration to decompose into seconds and nanoseconds.
    /// * `serializer` - Destination serializer.
    ///
    /// # Returns
    ///
    /// The destination serializer's result.
    ///
    /// # Errors
    ///
    /// Returns `S::Error` when serialization fails.
    #[inline]
    pub(crate) fn serialize<S>(value: &Duration, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        DurationPayload::from(value).serialize(serializer)
    }

    /// Deserializes and validates a `{ secs, nanos }` duration payload.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Source deserializer type.
    ///
    /// # Parameters
    ///
    /// * `deserializer` - Source deserializer.
    ///
    /// # Returns
    ///
    /// The decoded duration.
    ///
    /// # Errors
    ///
    /// Returns `D::Error` when decoding fails or nanoseconds are out of range.
    #[inline]
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Duration, D::Error>
    where
        D: Deserializer<'de>,
    {
        DurationPayload::deserialize(deserializer)?
            .try_into()
            .map_err(D::Error::custom)
    }
}

/// Canonical duration collection payload adapter.
pub(crate) mod duration_vec {
    use std::time::Duration;

    use serde::Deserializer;
    use serde::Serializer;

    use super::DurationPayload;
    use super::internal::ValidatedSequenceVisitor;

    /// Serializes durations as a sequence of `{ secs, nanos }` payloads.
    ///
    /// # Type Parameters
    ///
    /// * `S` - Destination serializer type.
    ///
    /// # Parameters
    ///
    /// * `values` - Durations to serialize in order.
    /// * `serializer` - Destination serializer.
    ///
    /// # Returns
    ///
    /// The destination serializer's sequence result.
    ///
    /// # Errors
    ///
    /// Returns `S::Error` when sequence serialization fails.
    #[inline]
    pub(crate) fn serialize<S>(values: &[Duration], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_seq(values.iter().map(DurationPayload::from))
    }

    /// Deserializes and validates a sequence of duration payloads.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Source deserializer type.
    ///
    /// # Parameters
    ///
    /// * `deserializer` - Source deserializer.
    ///
    /// # Returns
    ///
    /// Decoded durations in source order.
    ///
    /// # Errors
    ///
    /// Returns `D::Error` when decoding fails or any nanoseconds field is out
    /// of range.
    #[inline]
    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<Duration>, D::Error>
    where
        D: Deserializer<'de>,
    {
        ValidatedSequenceVisitor::<DurationPayload, Duration, _>::new(|value: DurationPayload| {
            value.try_into().map_err(str::to_owned)
        })
        .deserialize(deserializer)
    }
}

#[cfg(test)]
mod contract_boundary_tests {
    #[cfg(feature = "time")]
    #[test]
    fn test_instant_year_accepts_only_the_four_digit_wire_range() {
        assert!(super::validate_instant_year(0).is_ok());
        assert!(super::validate_instant_year(9999).is_ok());
        assert!(matches!(
            super::validate_instant_year(-1),
            Err(crate::ValueWireEncodeError::InstantYearOutOfRange { year: -1 }),
        ));
        assert!(matches!(
            super::validate_instant_year(10_000),
            Err(crate::ValueWireEncodeError::InstantYearOutOfRange { year: 10_000 }),
        ));
    }

    #[cfg(feature = "time")]
    #[test]
    fn test_instant_offset_preflight_only_rejects_actual_utc_year_crossings() {
        for input in [
            "0000-06-01T12:00:00+01:00",
            "9999-06-01T12:00:00-01:00",
            "0000-01-01T00:00:00+00:00",
            "9999-12-31T23:59:59-00:00",
        ] {
            let parsed = super::parse_instant(input).expect("in-range UTC year should parse");
            assert!(
                (0..=9999).contains(&parsed.year()),
                "unexpected normalized year for {input}"
            );
        }

        for input in ["0000-01-01T00:00:00+23:59", "9999-12-31T23:59:59-23:59"] {
            assert!(
                super::instant_offset_crosses_wire_year(input),
                "missed crossing for {input}"
            );
            assert!(super::parse_instant(input).is_err(), "accepted crossing input {input}");
        }
    }

    #[cfg(feature = "big-decimal")]
    #[test]
    fn test_decimal_scale_accepts_only_the_inclusive_wire_bound() {
        assert!(super::is_valid_big_decimal_scale(0));
        assert!(super::is_valid_big_decimal_scale(150_000));
        assert!(super::is_valid_big_decimal_scale(-150_000));
        assert!(!super::is_valid_big_decimal_scale(150_001));
        assert!(!super::is_valid_big_decimal_scale(-150_001));
        assert!(!super::is_valid_big_decimal_scale(i64::MIN));
    }
}
