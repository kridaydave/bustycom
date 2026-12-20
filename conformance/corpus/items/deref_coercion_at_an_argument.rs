// kind = "pass"
// stdout = "build\nchosen\nmutable\n5\nbuild\nbuild\n3 5\n"
// exit = 0
//
// rustc's deref coercion at an **argument** whose parameter is an inference's
// answer: clap_builder's `self.display_name.as_deref().unwrap_or(&self.name)`
// (`src/builder/command.rs:4551`), where `display_name: Option<String>` makes the
// default's type `&str` and `&self.name` is a `&Str` with
// `impl Deref for Str { type Target = str }`.
//
// A written call's argument already walks the chain (`text_len(&s)` is rustc's
// `&*s`); this row is the position that does not — a builtin call whose parameter
// this compiler types itself — and pins it beside the borrow and the `let` so the
// sites agree. The `&mut` half is the same coercion (rustc reaches `str` through
// `&mut Str` as `Deref` does), and an unsized target that is a slice is the other
// `Target` a `Deref` may name.
// ---
use std::ops::Deref;

struct Str {
    name: String,
}

impl Deref for Str {
    type Target = str;

    fn deref(&self) -> &str {
        &self.name
    }
}

struct Bytes(Vec<u32>);

impl Deref for Bytes {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        &self.0
    }
}

fn text_len(s: &str) -> usize {
    s.len()
}

fn main() {
    let s = Str { name: String::from("build") };
    let absent: Option<String> = None;
    let present: Option<String> = Some(String::from("chosen"));

    println!("{}", absent.as_deref().unwrap_or(&s));
    println!("{}", present.as_deref().unwrap_or(&s));

    let mut m = Str { name: String::from("mutable") };
    println!("{}", absent.as_deref().unwrap_or(&mut m));

    println!("{}", text_len(&s));
    let bound: &str = &s;
    println!("{}", bound);

    let chosen: &str = absent.as_deref().unwrap_or(&s);
    println!("{}", chosen);

    let b = Bytes(vec![4u32, 5, 6]);
    let no_slice: Option<&[u32]> = None;
    let items = no_slice.unwrap_or(&b);
    println!("{} {}", items.len(), items[1]);
}
