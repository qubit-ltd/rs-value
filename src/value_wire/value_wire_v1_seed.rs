// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Explicit Serde seed for decoding one V1 envelope.

use serde::Deserializer;
use serde::de::DeserializeSeed;

use super::ValueWirePayloadV1;
use super::ValueWireV1;
use super::deserialize_wire;

/// Explicit Serde seed for decoding one V1 envelope.
///
/// Use this seed with a decoder that enforces the resource limits appropriate
/// for the surrounding document. For complete JSON input, prefer the bounded
/// JSON decode helpers on `ValueWireV1`.
///
/// Malformed envelope input uses the fixed `invalid qubit-value wire
/// envelope` diagnostic, so field names and values from untrusted input are
/// not disclosed. A structurally valid envelope with an unsupported version
/// reports the received `u8` in an `unsupported qubit-value wire version`
/// diagnostic. Bounded helpers provide richer safe metadata through
/// `InvalidJson`. Resource
/// limits do not sanitize diagnostics, and reader or writer I/O sources may
/// contain application-defined details that require the application's logging
/// policy.
///
/// The map visitor accepts `version` and `value` in either order. Formats that
/// are not human-readable may also represent the envelope as a two-element
/// sequence in version/value order. This streaming Serde contract preserves
/// general format compatibility and does not provide the bounded JSON
/// helper's validate-before-version-dispatch guarantee. The payload seed
/// decodes only the payload and has no version field.
///
/// # Examples
///
/// With the `json` feature, a complete envelope can be decoded through the
/// public `JsonDecoder` entry point:
///
/// ```rust
/// # #[cfg(feature = "json")]
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use qubit_budget::json::{JsonDecodeLimits, JsonDecodeSession};
/// use qubit_json::decode::JsonDecoder;
/// use qubit_value::ValueWireV1Seed;
///
/// let limits = JsonDecodeLimits::builder().max_input_bytes(256usize).build();
/// let session = JsonDecodeSession::from_limits(limits);
/// let mut decoder = JsonDecoder::new(session);
/// let value = decoder.decode_unique_seed_utf8(
///     ValueWireV1Seed::new(),
///     br#"{"version":1,"value":{"scalar":{"int32":7}}}"#,
/// )?;
/// assert_eq!(value.into_container().data_type(), qubit_datatype::DataType::Int32);
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "json"))]
/// # fn main() {}
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ValueWireV1Seed;

impl ValueWireV1Seed {
    /// Creates a seed for one V1 envelope.
    ///
    /// # Returns
    ///
    /// A stateless seed to pass to a resource-bounded deserializer.
    #[must_use = "the seed should be passed to a bounded deserializer"]
    #[inline(always)]
    pub const fn new() -> Self {
        Self
    }
}

impl<'de> DeserializeSeed<'de> for ValueWireV1Seed {
    /// Validated V1 envelope produced by decoding the input.
    type Value = ValueWireV1;

    /// Deserializes one validated V1 runtime container into the DTO.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Serde deserializer supplying the V1 envelope, with input borrows
    ///   valid for `'de`.
    ///
    /// # Parameters
    ///
    /// * `self` - Stateless seed consumed by the decoding operation.
    /// * `deserializer` - Source of the envelope; the caller is responsible for
    ///   enforcing appropriate resource limits.
    ///
    /// # Returns
    ///
    /// The decoded and version-validated V1 envelope.
    ///
    /// # Errors
    ///
    /// Returns `D::Error` if decoding fails or the envelope declares an
    /// unsupported version. Malformed envelope diagnostics do not include
    /// input-derived field names or values.
    #[inline(always)]
    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserialize_wire(deserializer)
            .map(ValueWirePayloadV1::from_decoded)
            .map(ValueWireV1::new)
    }
}
