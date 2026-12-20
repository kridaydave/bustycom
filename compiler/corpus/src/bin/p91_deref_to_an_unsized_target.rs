// `&*place` through a user `Deref` whose `Target` is unsized — clap_builder's
// `&*sc.name` inside `_build_subcommand` (`src/builder/command.rs:4539`), where
// `sc.name: Str` (`src/builder/str.rs`) and `impl Deref for Str { type Target = str }`.
// The `deref` call's answer is the borrow itself: `&str` is the same two words a
// written `&str` is, so no place of the unsized target is built. The clap positions
// are all here — a bare argument, a `&str` parameter, a `format!` argument — beside
// the `&self.name` return site, a `Deref` to the unsized `[u32]`, and a sized-target
// `Deref` as a control. A `&mut` borrow of an unsized target still names no place to
// write through, and is refused by name: `deref_unsized_target_refused.rs` in the
// conformance corpus pins that sentence.

use std::ops::Deref;

// clap_builder's `Str` (`src/builder/str.rs`): one field, and a `Deref` whose
// `Target` is the unsized `str`.
struct Str { name: String }

impl Deref for Str {
    type Target = str;
    fn deref(&self) -> &str { &self.name }
}

struct SubCommand { name: Str }

// The position clap writes it in: `&*sc.name` as a `format!` argument.
fn bin_name(prefix: &str, sc: &SubCommand) -> String {
    format!("{}{}", prefix, &*sc.name)
}

// `&self.name` at a return site, beside the borrow.
impl Str {
    fn as_text(&self) -> &str { &self.name }
}

// A `Deref` to a slice is the same unsized-target shape.
struct Bytes(Vec<u32>);

impl Deref for Bytes {
    type Target = [u32];
    fn deref(&self) -> &[u32] { &self.0 }
}

// A `Deref` to a sized target: the shape that already worked, as a control.
struct Count(u32);

impl Deref for Count {
    type Target = u32;
    fn deref(&self) -> &u32 { &self.0 }
}

fn text_len(s: &str) -> usize { s.len() }

fn main() {
    let sc = SubCommand { name: Str { name: String::from("build") } };
    println!("{}", &*sc.name);
    println!("{}", text_len(&*sc.name));
    println!("{}", bin_name("app ", &sc));
    println!("{}", sc.name.as_text());
    let borrowed: &str = &*sc.name;
    println!("{} {}", borrowed, borrowed.len());

    let b = Bytes(vec![7u32, 8, 9]);
    let items: &[u32] = &*b;
    println!("{} {}", items.len(), items[1]);

    let n = Count(41);
    println!("{}", *n);
}
