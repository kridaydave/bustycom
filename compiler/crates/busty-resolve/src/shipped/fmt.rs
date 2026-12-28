//! `core::fmt`: the module a `{}` or a `{:?}` dispatches to, and the case
//! helpers `char`'s methods lower to.

use busty_store::{Intrinsic, Store};

use super::{item, value, Area, Builtins, TraitRow};
use crate::Resolution;

pub(super) const AREA: Area = Area {
    qualifiers: &["core::fmt", "std::fmt"],
    traits: &[
        TraitRow::materialised("Display").requires(&["fmt"]),
        TraitRow::materialised("Debug").requires(&["fmt"]),
        // The four radix traits, one required member each — rustc's `fmt` and
        // nothing else. A placeholder's type character never reaches them (a
        // `{:x}` of an integer is a leaf that prints the digits itself), so what
        // they exist for is the named use: `impl Octal for ItsType`, a bound
        // `T: LowerHex`, and `LowerHex::fmt(&x, f)`. `quote`'s
        // `IdentFragmentAdapter` is written as four such forwarding impls.
        TraitRow::materialised("Octal").requires(&["fmt"]),
        TraitRow::materialised("LowerHex").requires(&["fmt"]),
        TraitRow::materialised("UpperHex").requires(&["fmt"]),
        TraitRow::materialised("Binary").requires(&["fmt"]),
    ],
    locate: Some(locate),
    signature: None,
};

/// Find the shipped `core::fmt` floor in the registered tree. Absent when the
/// prelude was not spliced (a test that builds a tree by hand), and every caller
/// treats that as "no formatting surface" rather than panicking.
pub(super) fn locate(store: &Store, res: &Resolution, out: &mut Builtins) {
    if let Some(fmt) = res.child_module(store, res.root(), "core").and_then(|core| res.child_module(store, core, "fmt")) {
        out.fmt = Some(fmt);
        out.formatter = res.lookup_type(store, fmt, "Formatter");
        out.string = res.lookup_type(store, fmt, "String");
        out.arguments = res.lookup_type(store, fmt, "Arguments");
        out.error = res.lookup_type(store, fmt, "Error");
        out.display = res.lookup_type(store, fmt, "Display");
        out.debug = res.lookup_type(store, fmt, "Debug");
        out.octal = res.lookup_type(store, fmt, "Octal");
        out.lower_hex = res.lookup_type(store, fmt, "LowerHex");
        out.upper_hex = res.lookup_type(store, fmt, "UpperHex");
        out.binary = res.lookup_type(store, fmt, "Binary");
        out.result = res.lookup_type(store, fmt, "Result");
        if let Some(formatter) = out.formatter {
            for method in &res.methods {
                if method.self_def != formatter {
                    continue;
                }
                if let Some(intrinsic) = Intrinsic::of(&method.name) {
                    out.methods.insert(method.def, intrinsic);
                }
            }
        }
    }
    out.char_case = item(store, res, &["core", "fmt", "CaseMap"]);
    out.str_lowercase = value(store, res, &["core", "fmt", "lowercase_text"]);
    out.char_is_lower = value(store, res, &["core", "fmt", "is_lowercase_char"]);
    out.char_is_upper = value(store, res, &["core", "fmt", "is_uppercase_char"]);
    out.char_is_alphanumeric = value(store, res, &["core", "fmt", "is_alphanumeric_char"]);
    out.char_width_utf8 = value(store, res, &["core", "char_pred", "len_utf8"]);
    out.char_width_utf16 = value(store, res, &["core", "char_pred", "len_utf16"]);
    out.char_digit = value(store, res, &["core", "char_pred", "to_digit"]);
    // The class predicates, by rustc's own names. `value` answers `None` for a
    // crate whose demand never spliced `core::char_pred`, which is the same
    // answer a name the build does not carry gets.
    for name in CHAR_PREDICATES {
        if let Some(def) = value(store, res, &["core", "char_pred", name]) {
            out.char_preds.push((name, def));
        }
    }
}

/// The `char` class predicates the floor declares in `core::char_pred`, in
/// rustc's spelling. A name here is a function item a program can call or
/// carry, which is what `s.contains(char::is_whitespace)` reads.
const CHAR_PREDICATES: [&str; 16] = [
    "is_whitespace",
    "is_control",
    "is_alphanumeric",
    "is_lowercase",
    "is_uppercase",
    "is_ascii",
    "is_ascii_digit",
    "is_ascii_alphabetic",
    "is_ascii_alphanumeric",
    "is_ascii_lowercase",
    "is_ascii_uppercase",
    "is_ascii_whitespace",
    "is_ascii_control",
    "is_ascii_punctuation",
    "is_ascii_hexdigit",
    "is_ascii_graphic",
];
