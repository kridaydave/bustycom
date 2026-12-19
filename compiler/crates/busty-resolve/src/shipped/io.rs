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
        // `BufRead`'s two required methods are declared in the spliced source; the
        // rest are rustc's provided ones, which a call site may name. rustc's
        // supertrait `Read` is declared with it, so an impl of `BufRead` alone is
        // still refused the way rustc refuses it.
        TraitRow::members("BufRead").provides(&[
            "consume",
            "fill_buf",
            "has_data_left",
            "lines",
            "read_line",
            "read_until",
            "skip_until",
            "split",
        ]),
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
