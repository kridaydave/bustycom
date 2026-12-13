// kind = "pass"
// stdout = "held alpha 1\nelements 2\ndone\nhanded back alpha 4\n"
// exit = 0
// ---
// A struct whose field owns a buffer releases it when the struct drops: the text
// of a `String` field goes back to the allocator at the end of the scope that held
// the struct, and a struct that owns a `String` goes with it — as a local, as an
// element of a `Vec`, as a value a call handed back, and as one with a `Drop::drop`
// of its own, whose body runs before any field is released.
//
// The leak itself is pinned by `allocs == frees` under valgrind, not by this case's
// stdout: a program that never frees its `String` prints exactly the same lines as
// one that does. On master this program printed them all and lost one 5-byte block
// per construction (valgrind: `3 allocs, 2 frees`, `definitely lost: 27 bytes in 1
// blocks` on the one-field version), because `needs_glue` had no arm for a
// `String` and the struct's release skipped the field entirely.
//
// `v[0]` is not read here on purpose: reading an element that owns a buffer is
// refused by name (`items::element_owns_buffer_read_refused`), so a case that
// indexed this vector would pin a wall instead of a release.

struct Tagged {
    name: String,
    n: i64,
}

struct WithDrop {
    text: String,
}

impl Drop for WithDrop {
    fn drop(&mut self) {
        println!("handed back {}", self.text);
    }
}

fn make(n: i64) -> Tagged {
    Tagged { name: String::from("alpha"), n }
}

fn main() {
    let local = Tagged { name: String::from("alpha"), n: 1 };
    println!("held {} {}", local.name, local.n);

    let mut v: Vec<Tagged> = Vec::new();
    v.push(make(2));
    v.push(make(3));
    println!("elements {}", v.len());

    let _owned = WithDrop { text: String::from("alpha 4") };
    println!("done");
}
