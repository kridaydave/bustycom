// kind = "pass"
// stdout = "see 1\nsee 2\ndrop 1 of 2\ndrop 2 of 1\ncleared 0\nleaving\ndrop 3 of 3\n"
// exit = 0
//
// The element that owns a buffer and has a destructor of its own: its own
// `Drop::drop` runs before its fields are released, and the elements go in the
// vector's order — front to back on `clear`, and the ones a vector still holds
// when its scope ends. Each `drop N of M` line prints the length of the field the
// element owns, so the field is alive when the destructor reads it and released
// after it, which is rustc's order.
//
// The buffers themselves are invisible to stdout: `tests/vec_string_release.rs`
// runs the `Vec<String>` shapes under valgrind, and `items/vec_of_strings.rs` is
// the operation half of the same container.
// ---
struct Tagged {
    parts: Vec<u8>,
    tag: i64,
}

impl Drop for Tagged {
    fn drop(&mut self) {
        println!("drop {} of {}", self.tag, self.parts.len());
    }
}

fn main() {
    let mut v: Vec<Tagged> = Vec::new();
    v.push(Tagged { parts: vec![1, 2], tag: 1 });
    v.push(Tagged { parts: vec![3], tag: 2 });
    for item in &v {
        println!("see {}", item.tag);
    }
    v.clear();
    println!("cleared {}", v.len());
    let mut w: Vec<Tagged> = Vec::new();
    w.push(Tagged { parts: vec![4, 5, 6], tag: 3 });
    println!("leaving");
}
