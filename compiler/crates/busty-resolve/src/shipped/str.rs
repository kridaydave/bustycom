//! `core::str`: the text iterators a `&str` answers with, and the trait that
//! parses into a type.

use busty_store::Store;

use super::{item, value, Area, Builtins, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &[],
    traits: &[TraitRow::members("FromStr").requires(&["from_str"])],
    locate: Some(locate),
    signature: None,
};

fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    out.char_indices = item(store, res, &["core", "str", "CharIndices"]);
    out.chars = item(store, res, &["core", "str", "Chars"]);
    out.bytes = item(store, res, &["core", "str", "Bytes"]);
    out.str_escape_debug = item(store, res, &["core", "str", "EscapeDebug"]);
    // The scalar's twin, in the module rustc names it in. It lives in the same
    // `core::str` fragment because the escape itself is one table and one
    // `escape_into`, so a crate that reaches either reaches both.
    out.char_escape_debug = item(store, res, &["core", "char", "EscapeDebug"]);
    // The two byte questions a lexer asks are functions rather than types — the
    // floor's source, reached by the checker the way `chars()` reaches
    // `Chars::from_text`.
    out.str_is_char_boundary = value(store, res, &["core", "str", "is_char_boundary"]);
    out.char_len_utf8 = value(store, res, &["core", "str", "char_len_utf8"]);
}
