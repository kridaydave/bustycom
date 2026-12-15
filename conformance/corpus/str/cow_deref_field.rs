// kind = "pass"
// stdout = "abcdef abc ab\n6 false\nxyz x false\nxyz \"abcdef\"\n"
// exit = 0
//
// A `Cow<'a, str>` field read three ways: the written star (`&*self.value`), a
// range of that star (`&(*self.value)[..n]`), and the range rustc reaches without
// a star at all (`&self.value[..n]`, the indexing autoderef). `len` and
// `is_empty` are the two names method lookup finds one user `Deref` level down,
// and `{}`/`{:?}` still format the `Cow` itself rather than the view.
// ---
use std::borrow::Cow;

struct Holder<'a> {
    value: Cow<'a, str>,
}

impl<'a> Holder<'a> {
    fn text(&self) -> &str {
        &*self.value
    }

    fn head(&self, n: usize) -> &str {
        &(*self.value)[..n]
    }

    fn implicit(&self, n: usize) -> &str {
        &self.value[..n]
    }
}

fn main() {
    let owned = Holder { value: Cow::Owned(String::from("abcdef")) };
    println!("{} {} {}", owned.text(), owned.head(3), owned.implicit(2));
    println!("{} {}", owned.value.len(), owned.value.is_empty());
    let borrowed = Holder { value: Cow::Borrowed("xyz") };
    println!("{} {} {}", borrowed.text(), borrowed.head(1), borrowed.value.is_empty());
    println!("{} {:?}", borrowed.value, owned.value);
}
