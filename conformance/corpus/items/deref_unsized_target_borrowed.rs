// kind = "pass"
// stdout = "build\n5\napp build\nbuild\nbuild 5\n3 8\n41\n"
// exit = 0
//
// `&*place` through a user `Deref` whose `Target` is **unsized** — clap_builder's
// `&*sc.name` inside `_build_subcommand` (`src/builder/command.rs:4539`), where
// `sc.name: Str` (`src/builder/str.rs`) and `impl Deref for Str { type Target = str }`.
// The `deref` call's answer *is* the borrow: `&str` is the same two words a written
// `&str` is, so no place of the unsized target is needed and none is built.
//
// The positions are the ones the crate writes it in: a bare `println!` argument, a
// `&str` parameter, a `format!` argument (`bin_name`), and a `&self.name` returned at
// a return site beside the borrow. A `Deref` to the unsized `[u32]` is the same shape
// and reads as a slice afterwards. `Count` is the sized-target deref as a control, so
// the row also proves the walk did not change under it.
//
// A `&mut` borrow of an unsized target is a different shape — it needs a place to
// write through, and this build names none — and stays refused by name:
// `deref_unsized_target_refused.rs` beside this file pins that sentence.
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

impl Str {
    fn as_text(&self) -> &str {
        &self.name
    }
}

struct SubCommand {
    name: Str,
}

fn bin_name(prefix: &str, sc: &SubCommand) -> String {
    format!("{}{}", prefix, &*sc.name)
}

struct Bytes(Vec<u32>);

impl Deref for Bytes {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        &self.0
    }
}

struct Count(u32);

impl Deref for Count {
    type Target = u32;

    fn deref(&self) -> &u32 {
        &self.0
    }
}

fn text_len(s: &str) -> usize {
    s.len()
}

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
