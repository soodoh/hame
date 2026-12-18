//! Stead's wire protocol, which owns the Thread log item schema (ADR 0011, ADR 0014).
#![deny(missing_docs)]

pub mod thread_log;
mod timestamp;

pub use timestamp::{Timestamp, TimestampParseError};
