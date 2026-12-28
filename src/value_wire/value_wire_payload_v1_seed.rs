// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

//! Explicit Serde seed for decoding one unversioned V1 payload.

use serde::Deserialize;
use serde::Deserializer;
use serde::de::DeserializeSeed;

use super::ValueWirePayloadV1;
use super::WireShapeOwned;

/// Explicit Serde seed for decoding one unversioned V1 payload.
///
/// Use this seed with a decoder that enforces the resource limits appropriate
/// for the surrounding document. For complete JSON input, prefer the
/// bounded JSON decode helpers on `ValueWirePayloadV1`.
///
/// This generic Serde seed preserves the surrounding deserializer's error
/// semantics; its diagnostics may contain input-derived text. Bounded helpers
/// map target-deserialization failures to `InvalidJson` metadata containing
/// only the Serde category and location. Resource limits do not sanitize
/// diagnostics, and reader or writer I/O sources may contain
/// application-defined details that require the application's logging policy.
///
/// # Examples
///
/// With the `json` feature, use it when the surrounding protocol owns the
/// version envelope and its decoder session:
///
/// ```rust
/// # #[cfg(feature = "json")]
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use qubit_budget::json::{JsonDecodeLimits, JsonDecodeSession};
/// use qubit_json::decode::JsonDecoder;
/// use qubit_value::ValueWirePayloadV1Seed;
///
/// let limits = JsonDecodeLimits::builder().max_input_bytes(256usize).build();
/// let session = JsonDecodeSession::from_limits(limits);
/// let mut decoder = JsonDecoder::new(session);
/// let payload = decoder.decode_unique_seed_utf8(
///     ValueWirePayloadV1Seed::new(),
///     br#"{"scalar":{"int32":7}}"#,
/// )?;
/// assert_eq!(payload.into_container().data_type(), qubit_datatype::DataType::Int32);
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "json"))]
/// # fn main() {}
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ValueWirePayloadV1Seed;

impl ValueWirePayloadV1Seed {
    /// Creates a seed for one unversioned V1 payload.
    ///
    /// # Returns
    ///
    /// A stateless seed to pass to the surrounding protocol's deserializer.
    #[must_use = "the seed should be passed to a bounded deserializer"]
    #[inline(always)]
    pub const fn new() -> Self {
        Self
    }
}

impl<'de> DeserializeSeed<'de> for ValueWirePayloadV1Seed {
    /// Owned scalar-or-collection payload decoded without a version envelope.
    type Value = ValueWirePayloadV1;

    /// Deserializes one unversioned V1 shape.
    ///
    /// # Type Parameters
    ///
    /// * `D` - Serde deserializer whose input is valid for `'de` and whose
    ///   resource limits are controlled by the surrounding protocol.
    ///
    /// # Parameters
    ///
    /// * `self` - Stateless seed consumed by this decoding operation.
    /// * `deserializer` - Decoder positioned at one unversioned V1 payload.
    ///
    /// # Returns
    ///
    /// An owned payload preserving the decoded scalar or collection shape.
    ///
    /// # Errors
    ///
    /// Propagates `D::Error` when the input cannot be decoded as a V1 shape,
    /// preserving the deserializer's diagnostics, which may contain input text.
    #[inline(always)]
    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        // The guard runs only once, before recursive JSON decoding. Require
        // the same headroom on the caller's stack as on a fresh stack.
        #[cfg(feature = "json")]
        const DECODE_STACK_SIZE: usize = 1024 * 1024;

        let deserialize_shape = || WireShapeOwned::deserialize(deserializer);
        #[cfg(feature = "json")]
        let shape = stacker::maybe_grow(DECODE_STACK_SIZE, DECODE_STACK_SIZE, deserialize_shape)?;
        #[cfg(not(feature = "json"))]
        let shape = deserialize_shape()?;

        Ok(ValueWirePayloadV1::from_decoded(shape.into()))
    }
}
