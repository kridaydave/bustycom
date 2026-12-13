// A struct's owned field is released when the struct drops, and the release order
// is rustc's: a value's own `Drop::drop` runs before any field, the fields then go
// in declaration order, and a struct that owns a `String` takes its text with it —
// as a local, as a field of a parent, as a `Vec` element, and as a value a call
// handed back.
//
// The leak cannot be pinned by stdout: a program that never frees its text prints
// these same lines. It is pinned by valgrind instead — `allocs == frees` and
// `definitely lost: 0` at exit, on a program that builds and drops N of each shape
// — and master read `3 allocs, 2 frees` and `27 bytes in 1 blocks definitely lost`
// on the one-field shape this opens with. What this program pins is the part stdout
// can see: which destructors run, and in what order.
struct Tagged {
    name: String,
    n: i64,
}

struct Marked {
    tag: u32,
}

impl Drop for Marked {
    fn drop(&mut self) {
        println!("marked {}", self.tag);
    }
}

struct Holder {
    first: Marked,
    text: String,
    second: Marked,
}

fn make(n: i64) -> Tagged {
    Tagged { name: String::from("made"), n }
}

fn main() {
    let local = Tagged { name: String::from("local"), n: 1 };
    println!("{} {}", local.name, local.n);

    let made = make(2);
    println!("{} {}", made.name, made.n);

    let mut v: Vec<Tagged> = Vec::new();
    v.push(make(3));
    println!("{}", v.len());

    let _holder = Holder {
        first: Marked { tag: 1 },
        text: String::from("held"),
        second: Marked { tag: 2 },
    };
    println!("holder");
}
