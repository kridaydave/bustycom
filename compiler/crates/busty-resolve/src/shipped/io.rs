//! `std::io`: the reading and writing traits, whose `Write` is also
//! `core::fmt`'s — one name, one row, both libraries' members.

use super::{Area, TraitRow};

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[
        TraitRow::members("Read").provides(&[
            "by_ref", "bytes", "chain", "is_read_vectored", "read", "read_array", "read_be", "read_buf",
            "read_buf_exact", "read_exact", "read_le", "read_to_end", "read_to_string", "read_vectored",
            "take",
        ]),
        TraitRow::members("Seek").provides(&["rewind", "seek_relative", "stream_len", "stream_position"]),
        // `core::fmt::Write` and `std::io::Write` carry the same name and a name
        // either one declares is allowed, so the row is their union: `write_fmt`
        // is both libraries' member.
        TraitRow::members("Write").provides(&[
            "by_ref", "is_write_vectored", "write_all", "write_all_vectored", "write_fmt", "write_vectored",
        ]),
    ],
    locate: None,
    signature: None,
};
