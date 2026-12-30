//! What two copies of a FigCraft document differ in, and merging them: the object/property model
//! over [`Document`], change sets, and the three-way merge behind local branches. Pure library: it
//! reads and writes nothing outside memory.
//!
//! - A [`Replica`] is one copy of the state: the document plus each node's fractional position key
//!   ([`frac`]).
//! - [`diff`] turns an edit (one document and another) into a batch of [`Change`]s at property
//!   granularity; [`Replica::apply`] applies a batch.
//! - [`merge`] is the three-way merge behind branches: what a branch and its main file changed
//!   since the branch was made, their conflicts, and one merged into the other.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod change;
mod diff;
mod docprops;
pub mod frac;
pub mod merge;
pub mod replica;

pub use change::Target;
pub use change::{Change, DocProp, Entry, Json, Prop};
pub use diff::{Diff, diff, diff_restoring};
pub use figcraft_doc::{Document, NodeGuid, NodeId};
pub use replica::{Applied, Mode, Replica};

/// What can go wrong comparing or merging.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    /// A change names a node that doesn't exist (or no longer does).
    #[error("no such node {0}")]
    Unknown(NodeId),
    /// A change is not valid.
    #[error("{0}")]
    Invalid(String),
    /// A property's value can't be written as a change.
    #[error("can't encode: {0}")]
    Encode(String),
    /// A change's value isn't what its property holds.
    #[error("can't decode: {0}")]
    Decode(String),
}

#[cfg(test)]
mod board_tests;
#[cfg(test)]
mod diff_tests;
#[cfg(test)]
mod frac_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod keyed_list_tests;
#[cfg(test)]
mod merge_list_tests;
#[cfg(test)]
mod merge_tests;
