//! A zero-`syn`, zero-`proc_macro2` streaming front end for one function body.
//!
//! [`lex`] turns a body's source bytes into a flat token vector with absolute
//! byte spans; [`body::parse_body`] walks that vector with a recursive-descent
//! parser and a precedence-climbing expression parser and builds the exact
//! [`crate::BodyTree`] the rest of the compiler reads. Nothing here names `syn`
//! or `proc_macro2`, and no token allocates.
//!
//! The differential test in `tests/fast_body_diff.rs` parses every function body
//! in the conformance corpus with both this module and [`crate::SynFrontend`] and
//! asserts the two trees are structurally identical, node for node and span for
//! span.

pub mod body;
pub mod lex;
pub mod refusals;

pub use body::{parse_body, parse_body_cfg, Refusal};
pub use lex::{lex, Delim, Kind, LexError, Lexed, Token};
