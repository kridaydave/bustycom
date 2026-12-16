// kind = "pass"
// stdout = "alpha 1\nbeta 2\nbeta\n1\n2\n"
// exit = 0
//
// `Index` as a container writes it, which is `clap_builder`'s two impls
// (`src/mkeymap.rs:156`, `src/builder/command.rs:5234`) in miniature: the key is a
// reference (`Index<&'_ Id>`), the output is a struct that owns text, and the read
// is a borrow — `&cmd.get_keymap()[&key]` — so nothing is copied out of the map.
//
// The four shapes in order: a borrow of an index whose base is a place, the same
// through a getter that hands back `&MKeyMap` (the base is a *value*, and only
// because it is a reference does the borrow outlive the statement), a value read
// of a `Copy` output, and a key type that is a struct rather than a `usize`.
//
// Every read here is through the reference the call hands back — `let first =
// &cmd.map[&alpha]` and then fields of `*first`. A field read *through* the index
// (`cmd.map[&alpha].value`) is refused by name: the place would be a projection
// of a call's return, which this build does not walk
// (`items/index_impl_field_read_refused` pins that).
// ---
use std::ops::Index;

#[derive(PartialEq, Eq)]
struct Id(&'static str);

struct Arg {
    id: Id,
    value: String,
}

struct MKeyMap {
    args: Vec<Arg>,
}

impl MKeyMap {
    fn find(&self, key: &Id) -> Option<&Arg> {
        for arg in &self.args {
            if arg.id == *key {
                return Some(arg);
            }
        }
        None
    }
}

impl Index<&'_ Id> for MKeyMap {
    type Output = Arg;

    fn index(&self, key: &Id) -> &Self::Output {
        match self.find(key) {
            Some(arg) => arg,
            None => &self.args[0],
        }
    }
}

struct Command {
    map: MKeyMap,
}

impl Command {
    fn get_keymap(&self) -> &MKeyMap {
        &self.map
    }
}

struct Sizes(Vec<u64>);

impl Index<usize> for Sizes {
    type Output = u64;

    fn index(&self, at: usize) -> &Self::Output {
        &self.0[at]
    }
}

fn main() {
    let cmd = Command {
        map: MKeyMap {
            args: vec![
                Arg { id: Id("alpha"), value: String::from("1") },
                Arg { id: Id("beta"), value: String::from("2") },
            ],
        },
    };
    let alpha = Id("alpha");
    let beta = Id("beta");
    let first = &cmd.map[&alpha];
    println!("{} {}", first.id.0, first.value);
    let second = &cmd.get_keymap()[&beta];
    println!("{} {}", second.id.0, second.value);
    println!("{}", second.id.0);
    let sizes = Sizes(vec![1, 2]);
    println!("{}", sizes[0]);
    println!("{}", sizes[1]);
}
