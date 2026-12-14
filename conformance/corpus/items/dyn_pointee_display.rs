// kind = "pass"
// stdout = "expected a sequence of length 3\nexpected a string\ninvalid type: expected a sequence of length 7\na map\n"
// exit = 0
//
// `impl Display for dyn Expected + '_`, which is serde_core's `de::Expected`:
// the trait object is the type an `impl` block is *for*, and the block's `&self`
// is the two-word `&dyn Expected` a parameter of that type already is.
//
// Every line here goes through a different way of reaching the object, and the
// two concrete types answer differently on purpose:
//
// - `describe(&InSeq(3))` and `describe(&InStr("a string"))` format a `&dyn
//   Expected` inside a callee, so a build that settled one table for the whole
//   `dyn Expected` row prints the first type's sentence twice;
// - `message.describe()` keeps the object in a struct field and formats it from
//   there, the "trait object in a field, called through it" shape;
// - `println!("{}", object)` formats the object directly, where the formatter
//   has no `Display` slot in the table (`Expected` has no `Display` supertrait)
//   and must reach the `impl Display for dyn Expected` instead;
// - the body of that impl is `Expected::fmt(self, f)`, UFCS naming the object's
//   own method, which dispatches through the value's table rather than looking
//   for an impl of `Expected` for `&dyn Expected` — there is none.
//
// The `+ '_` is the lifetime bound serde writes; this build erases lifetimes, so
// an object written with one is the same object as `dyn Expected`.
// ---
use std::fmt::{self, Display};

trait Expected {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result;
}

struct InSeq(usize);
struct InStr(&'static str);

impl Expected for InSeq {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "a sequence of length {}", self.0)
    }
}

impl Expected for InStr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Display for dyn Expected + '_ {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        Expected::fmt(self, f)
    }
}

struct Message<'a> {
    text: &'static str,
    expected: &'a dyn Expected,
}

impl<'a> Message<'a> {
    fn describe(&self) -> String {
        format!("{}: expected {}", self.text, self.expected)
    }
}

fn describe(exp: &dyn Expected) -> String {
    format!("expected {}", exp)
}

fn main() {
    println!("{}", describe(&InSeq(3)));
    println!("{}", describe(&InStr("a string")));
    let message = Message { text: "invalid type", expected: &InSeq(7) };
    println!("{}", message.describe());
    let object: &dyn Expected = &InStr("a map");
    println!("{}", object);
}
