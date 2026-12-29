//! Core domain model, SQLite persistence, and UN/CEFACT CII D16B XML serializer
//! for `erechnung` (ZUGFeRD 2.3 EN 16931 & XRechnung 3.0).

pub mod cii;
pub mod domain;
pub mod error;
pub mod storage;

pub use error::{CoreError, CoreResult};
