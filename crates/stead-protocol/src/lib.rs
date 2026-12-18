//! Stead's wire protocol, which owns the Thread log item schema (ADR 0011, ADR 0014).
//!
//! [`codec`] turns bytes into [`Frame`](codec::Frame)s and back, for both framings, so
//! every transport shares one codec. A control frame is a [`ControlFrame`], which is JSON
//! by the wire conventions:
//!
//! - Enums are internally tagged with a `type` field, and names are snake_case.
//! - Timestamps are [`Timestamp`]s: RFC 3339 UTC with milliseconds.
//! - Ids are strings: a [`Ulid`] for ids Steady assigns, and a [`UuidV7`] for client
//!   request ids.
#![deny(missing_docs)]

pub mod codec;
mod control;
mod wire;

pub use control::ControlFrame;
pub use wire::{ParseWireValueError, Timestamp, Ulid, UuidV7};
