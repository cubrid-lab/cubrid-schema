//! Read-only CUBRID schema inspection.
//!
//! The crate separates live catalog reads ([`catalog`]) from a normalized
//! model ([`model`]) and a versioned JSON envelope ([`snapshot`]). It never
//! changes the inspected database.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod catalog;
pub mod ddl;
pub mod diff;
pub mod exit;
pub mod model;
pub mod snapshot;
