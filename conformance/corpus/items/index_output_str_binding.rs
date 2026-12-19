// kind = "pass"
// stdout = "alpha\nbeta\n5\n<alpha>\nfalse\n[2, 3]\n3\nsolo\n4\n"
// exit = 0
//
// An associated-type binding whose value is an unsized type: `csv`'s
// `impl Index<usize> for StringRecord { type Output = str; }` at
// `src/string_record.rs:657`, which was refused
//
//     error[E0277]: the size for values of type `str` cannot be known at
//     compilation time: the type `Output` binds
//
// because the binding was read as a value slot. A binding names a *type*: the
// trait's method hands `&Self::Output`, and `Index` declares
// `type Output: ?Sized`, so `str` is a legal thing for it to name. Sizedness is
// the business of places, and the `&` in the method's return is the place.
//
// Every shape a caller writes is here. `let s = &v[0]` binds the reference the
// call hands back; `&v[1]` formats it directly; `v[0].len()` is a read through
// it; `&v[0]` inside a `format!` and `v[0] == v[1]` are the other two read
// contexts. The `[u8]` binding beside them is the same shape with the other
// unsized spelling, and `Named` is a trait of this crate that writes `?Sized`
// itself — the relaxation is the declaration's, not `Index`'s.
//
// The refused neighbours are pinned too: a `str` binding under a declaration
// that kept the default (`errors/assoc_str_binding_under_sized_declaration`),
// and a position that asks for the *value* (`errors/index_output_str_read_as_value`).
// ---
use std::ops::Index;

struct Words(Vec<&'static str>);

impl Index<usize> for Words {
    type Output = str;

    fn index(&self, at: usize) -> &str {
        self.0[at]
    }
}

struct Tail(Vec<u8>);

impl Index<usize> for Tail {
    type Output = [u8];

    fn index(&self, at: usize) -> &Self::Output {
        &self.0[at..]
    }
}

trait Named {
    type Name: ?Sized;

    fn name(&self) -> &Self::Name;
}

struct One(&'static str);

impl Named for One {
    type Name = str;

    fn name(&self) -> &str {
        self.0
    }
}

fn main() {
    let w = Words(vec!["alpha", "beta"]);
    let s = &w[0];
    println!("{}", s);
    println!("{}", &w[1]);
    println!("{}", w[0].len());
    println!("{}", format!("<{}>", &w[0]));
    println!("{}", w[0] == w[1]);
    let t = Tail(vec![1, 2, 3]);
    let rest = &t[1];
    println!("{:?}", rest);
    println!("{}", t[0].len());
    let o = One("solo");
    let n = o.name();
    println!("{}", n);
    println!("{}", o.name().len());
}
