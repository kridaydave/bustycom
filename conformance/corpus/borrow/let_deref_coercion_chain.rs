// kind = "pass"
// stdout = "text text text leaf\n3 box box word word\nbare 4\n"
// exit = 0
//
// ---
// A `let` annotation is rustc's deref-coercion site, and the coercion is the
// whole dereference chain rather than one step of it: `&&String` and `&&&String`
// reach `str`, `&&Vec<u8>` reaches `[u8]`, `&Box<String>` reaches both the
// `String` inside the box and the text it holds, and a `Deref` impl the crate
// declares is a step like any other. Each binding below was `E0308` before the
// `let` site walked the chain — the one-step arms in `coerce` answered
// `&String`, `&Vec<T>` and `&C` to `&dyn` and nothing deeper.
//
// The refusals the same rule must keep are in `errors/`: `&&String` written where
// `&&str` is wanted is `E0308`, because `&str` is not what dereferencing a
// `String` gives, and an array inside a box does not reach a slice, because the
// array-to-slice step is an unsizing and not a `Deref`.
use std::ops::Deref;

struct Word {
    text: String,
}

impl Deref for Word {
    type Target = String;
    fn deref(&self) -> &String {
        &self.text
    }
}

struct Bare {
    text: String,
}

impl Deref for Bare {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

fn main() {
    let s = String::from("text");
    let a: &String = &s;
    let b: &&String = &a;
    let c: &&&String = &b;
    let one: &str = a;
    let two: &str = b;
    let three: &str = c;

    let t: &str = "leaf";
    let rt: &&str = &t;
    let rrt: &&&str = &rt;
    let leaf: &&str = rrt;

    let v = vec![1u8, 2, 3];
    let av: &Vec<u8> = &v;
    let avv: &&Vec<u8> = &av;
    let slice: &[u8] = avv;

    let boxed: Box<String> = Box::new(String::from("box"));
    let rb: &Box<String> = &boxed;
    let box_text: &str = rb;
    let box_ref: &String = rb;

    let w = Word { text: String::from("word") };
    let rw: &Word = &w;
    let word_text: &str = rw;
    let word_ref: &String = rw;
    let word_deep: &str = word_ref;

    let bare = Bare { text: String::from("bare") };
    let rbare: &Bare = &bare;
    let bare_text: &str = rbare;

    println!("{} {} {} {}", one, two, three, leaf);
    println!("{} {} {} {} {}", slice.len(), box_text, box_ref, word_text, word_deep);
    println!("{} {}", bare_text, word_text.len());
}
