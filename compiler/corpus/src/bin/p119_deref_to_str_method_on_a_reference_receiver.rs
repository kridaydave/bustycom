//! A `Deref<Target = str>` method one wrapper deep, reached from a receiver that
//! is a *reference* to the wrapper. `self.as_bytes()` inside
//! `impl AsRef<[u8]> for Str` is clap_builder's `builder/str.rs:147`
//! (`self: &Str`), and the same expression on a by-value wrapper compiled — the
//! text's own methods are answered by a step that only fired for the by-value
//! spelling, so the reference receiver fell through to the walk's depth refusal
//! for a method that is one wrapper deep.
//!
//! Every shape prints its answer: the wall was a refusal, so a wrong answer has
//! to be visible here too. The last two lines are the guard — a wrapper's own
//! method and a method written for the wrapper must win over the text's, exactly
//! as rustc's probe prefers them.

use std::ops::Deref;

struct Text(String);

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl Text {
    fn own_len(&self) -> usize {
        self.0.len()
    }
    fn inherent_bytes(&self) -> usize {
        self.0.len() + 1
    }
}

// The reduction: the text's own `as_bytes` through the deref, inside a trait
// impl whose body receiver is `&self`.
impl AsRef<[u8]> for Text {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

fn trim_through_a_reference(text: &Text) -> &str {
    text.trim()
}

fn bytes_through_a_reference(text: &Text) -> usize {
    text.as_bytes().len()
}

struct Bytes(Vec<u8>);

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

struct Inner {
    n: usize,
}

impl Inner {
    fn doubled(&self) -> usize {
        self.n * 2
    }
}

struct Outer(Inner);

impl Deref for Outer {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

// The guard: a wrapper whose own `as_bytes` must answer, not the text's.
struct Owned(String);

impl Deref for Owned {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl Owned {
    fn as_bytes(&self) -> usize {
        999
    }
}

trait Loud {
    fn shout(&self) -> &'static str;
}

impl Loud for Text {
    fn shout(&self) -> &'static str {
        "wrapper"
    }
}

fn shout_through_a_reference(text: &Text) -> &'static str {
    text.shout()
}

fn main() {
    let text = Text(String::from("  clap_builder  "));
    // By value and by reference answer the same text.
    println!("value trim [{}]", text.trim());
    println!("reference trim [{}]", trim_through_a_reference(&text));
    println!("value bytes {}", text.as_bytes().len());
    println!("reference bytes {}", bytes_through_a_reference(&text));
    println!("len through the deref {}", text.len());
    // The impl's own body, which is the wall.
    println!("as_ref inside the impl {}", text.as_ref().len());
    println!("own_len {}", text.own_len());
    println!("inherent receiver {}", text.inherent_bytes());
    // A `Deref` to a slice and to a user type, both through a reference.
    let bytes = Bytes(vec![1, 2, 3, 4]);
    println!(
        "slice first {:?} count {} len {}",
        bytes.first(),
        bytes.iter().count(),
        bytes.len()
    );
    let outer = Outer(Inner { n: 21 });
    println!("user target {}", outer.doubled());
    // The guard: the wrapper's own `as_bytes` and its trait's `shout` win.
    println!("guard as_bytes {}", Owned(String::from("x")).as_bytes());
    println!("guard shout {}", shout_through_a_reference(&text));
}
