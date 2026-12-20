// rustc's deref coercion at an argument whose parameter is an inference's answer —
// clap_builder's `self.display_name.as_deref().unwrap_or(&self.name)`
// (`src/builder/command.rs:4551`), where `Option<String>` fixes the default's type
// as `&str` and `&self.name` is a `&Str` with `impl Deref for Str { type Target = str }`.
// A written call's argument already walks the chain (`text_len(&s)`); the builtin
// calls whose arguments this build types itself (`unwrap_or`) are the position that
// did not. The `&mut` half is the same coercion, and a `Deref` to `[u32]` is the
// other unsized target. `Count` is a `Deref` to a target that is not text, the
// shape that must stay `E0308`.

use std::ops::Deref;

struct Str { name: String }

impl Deref for Str {
    type Target = str;
    fn deref(&self) -> &str { &self.name }
}

struct Bytes(Vec<u32>);

impl Deref for Bytes {
    type Target = [u32];
    fn deref(&self) -> &[u32] { &self.0 }
}

struct Count(u32);

impl Deref for Count {
    type Target = u32;
    fn deref(&self) -> &u32 { &self.0 }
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

    let b = Bytes(vec![4u32, 5, 6]);
    let no_slice: Option<&[u32]> = None;
    let items = no_slice.unwrap_or(&b);
    println!("{} {}", items.len(), items[1]);

    let n = Count(41);
    println!("{}", *n);
}
