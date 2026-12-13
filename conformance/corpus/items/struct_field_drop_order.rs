// kind = "pass"
// stdout = "body\nsecond body\nOwned::drop\ndrop owned.a\ndrop outer.head\ndrop mid.first\ndrop mid.second\ndrop outer.tail\n"
// exit = 0
// ---
// The order a struct releases itself in, with the destructors as the witness:
// a value's own `Drop::drop` runs before any of its fields, the fields then go in
// declaration order, and a field that is itself an owning struct takes its own
// fields with it before the parent's next field is reached — `mid.first` and
// `mid.second` come out between `outer.head` and `outer.tail`.
//
// This is the case that pins the *order* a `String` field is released in, which no
// stdout can show directly: the two `P` fields either side of `Mid::text` bracket
// it, so a release that ran the fields out of order, or a `Drop::drop` deferred
// until after the fields, moves one of these lines. The `String`'s own buffer is
// pinned by `allocs == frees` under valgrind on the neighbouring case
// (`struct_field_owns_buffer_drop`); on master both cases printed every line above
// and leaked the two texts, because the struct's release had no `String` arm.
//
// A field of a value the parent moved out is not released twice here: a field read
// of a type that owns a buffer is refused by name
// (`field_move_of_buffer_refused`), the shape BUST-273's cut lifts.

struct P {
    tag: &'static str,
}

impl Drop for P {
    fn drop(&mut self) {
        println!("drop {}", self.tag);
    }
}

struct Mid {
    first: P,
    text: String,
    second: P,
}

struct Outer {
    head: P,
    mid: Mid,
    tail: P,
}

struct Owned {
    a: P,
    text: String,
}

impl Drop for Owned {
    fn drop(&mut self) {
        println!("Owned::drop");
    }
}

fn main() {
    let _o = Outer {
        head: P { tag: "outer.head" },
        mid: Mid { first: P { tag: "mid.first" }, text: String::from("x"), second: P { tag: "mid.second" } },
        tail: P { tag: "outer.tail" },
    };
    println!("body");

    let _d = Owned { a: P { tag: "owned.a" }, text: String::from("y") };
    println!("second body");
}
