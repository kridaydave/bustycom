// A `Deref` impl's unsized target is a place, not a value: reading it in a value
// position is rustc's E0308, expected `&str`, found `str`. This build answered
// the reference the impl's `deref` returns and silently accepted the program —
// the same over-acceptance as a fallback that admits what the position refuses,
// so the return-position shape is pinned against returning.
//
// The reader shapes the same binary must keep accepting live in
// `src/bin/p120_deref_target_readers.rs` and
// `src/bin/p120_deref_target_in_place_position.rs`.
use std::ops::Deref;

struct Text(String);

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

fn get(s: &Text) -> &str {
    (**s)
}

fn main() {
    let t = Text("hi".into());
    println!("{}", get(&t).len());
}
