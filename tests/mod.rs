// =============================================================================
//    Copyright (c) 2025 - 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
//! # Value Processing Module Tests
//!
//! Provides integration tests for the value processing framework.

mod helpers_tests;
pub(crate) use helpers_tests::decode_value_wire_payload_str;
pub(crate) use helpers_tests::decode_value_wire_payload_value;
#[cfg(feature = "json")]
pub(crate) use helpers_tests::decode_value_wire_slice;
pub(crate) use helpers_tests::decode_value_wire_str;
pub(crate) use helpers_tests::decode_value_wire_value;
mod contracts;
#[cfg(all(feature = "converter", feature = "json"))]
pub(crate) use self::internal::deep_json_helpers;
#[cfg(all(feature = "converter", feature = "json"))]
mod internal {
    pub(crate) mod deep_json_helpers;
}
mod finite_float_tests;
mod identity;
mod into_value_default_tests;
#[cfg(all(feature = "converter", feature = "json"))]
mod json_tests;
mod multi_values;
mod named_multi_values_tests;
mod named_multi_values {
    mod internal {
        mod named_multi_values_wire_owned_tests;
        mod named_multi_values_wire_ref_tests;
    }
}
mod named_value_tests;
mod named_value {
    mod internal {
        mod named_value_wire_owned_tests;
        mod named_value_wire_ref_tests;
    }
}
#[cfg(feature = "json")]
mod json_feature_unification_tests;
mod numeric_comparison_error_tests;
#[cfg(all(feature = "converter", feature = "json"))]
mod strict_json_tests;
mod strict_value_read_tests;
mod value;
mod value_container_tests;
#[cfg(feature = "converter")]
mod value_error_tests;
#[cfg(feature = "converter")]
mod value_missing_tests;
mod value_type_table_tests;
#[cfg(feature = "json")]
mod value_wire;
#[cfg(feature = "json")]
mod value_wire_tests;
mod wide_integer_tests;
mod wide_integer {
    mod internal {
        mod display_integer_tests;
        mod integer_visitor_tests;
        mod parsed_integer_tests;
    }
}
mod wire {
    mod decimal {
        mod internal {
            mod decimal_visitor_tests;
            mod display_decimal_tests;
            mod parsed_decimal_tests;
        }
        mod decimal_tests;
    }
    mod internal {
        #[cfg(feature = "big-decimal")]
        mod big_decimal_payload_tests;
        mod duration_payload_tests;
    }
}
#[cfg(feature = "time")]
mod temporal_contract_tests;
mod wire_tests;
