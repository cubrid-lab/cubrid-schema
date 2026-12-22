//! Read-only CUBRID schema inspection.
//!
//! The crate separates live catalog reads ([`catalog`]) from a normalized
//! model ([`model`]). It never changes the inspected database.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod catalog;
pub mod model;
