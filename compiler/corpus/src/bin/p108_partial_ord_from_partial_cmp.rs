// The comparison traits *provide* members from the one method an impl must write,
// and an impl is written to that required method: `impl PartialOrd` states
// `partial_cmp` and leaves `lt`/`le`/`gt`/`ge` to the trait. This build's rows
// declared the four as required and the required one as nothing, so every operator
// over such a type was `E0277 ... it has no PartialOrd impl` — a refusal of a
// program that has the impl, in the spelling every hand-written impl and every
// derived one in a real crate writes.
//
// The answers are rustc's provided bodies, not a direction invented for the
// operator: `lt` is `partial_cmp(..) == Some(Less)` and `le` is `Some(Less) or
// Some(Equal)`, so an **unordered** pair — `None`, the payload of `Loose` below —
// is `false` for all four. Reading `le` as `!gt` would answer `true` there, which
// is the class no verdict lane can see, so the `None` row is here beside the
// ordered ones. Beside it: the derive's own shape (it writes the four methods, so
// it must keep working), the four method spellings, the trait-qualified spelling,
// and `Ord`'s provided `min`/`max`/`clamp` from a `cmp` the impl did write.
use std::cmp::Ordering;

struct Id {
    n: i64,
}

impl PartialEq for Id {
    fn eq(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

impl PartialOrd for Id {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.n == other.n {
            Some(Ordering::Equal)
        } else if self.n < other.n {
            Some(Ordering::Less)
        } else {
            Some(Ordering::Greater)
        }
    }
}

// A relation that orders nothing: every pair is `None`, which is rustc's answer
// for a `NaN` and for any partial relation. All four operators are `false` here.
struct Loose {
    n: i64,
}

impl PartialEq for Loose {
    fn eq(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

impl PartialOrd for Loose {
    fn partial_cmp(&self, _other: &Self) -> Option<Ordering> {
        None
    }
}

// The derive over a field whose own `PartialOrd` states `partial_cmp` alone: the
// generated body compares the fields to answer its own `lt`.
#[derive(PartialEq, PartialOrd)]
struct Holder {
    at: Id,
    tag: u8,
}

// A derived `Ord` writes `cmp` and nothing else, so `min`/`max`/`clamp` are the
// trait's provided bodies.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Ran {
    n: u8,
}

fn main() {
    let one = Id { n: 1 };
    let two = Id { n: 2 };
    let also_two = Id { n: 2 };
    println!("{} {} {} {}", one < two, one <= two, one > two, two >= also_two);
    println!("{} {} {}", one < one, one <= one, one >= one);

    let x = Loose { n: 5 };
    let y = Loose { n: 6 };
    println!("{} {} {} {}", x < y, x <= y, x > y, x >= y);
    println!("{} {}", x == x, x <= x);

    println!("{} {} {} {}", one.lt(&two), one.le(&two), one.gt(&two), one.ge(&two));
    println!("{} {} {}", PartialOrd::lt(&one, &two), PartialOrd::lt(&two, &one), PartialOrd::ge(&also_two, &two));

    let a = Holder { at: Id { n: 1 }, tag: 9 };
    let b = Holder { at: Id { n: 1 }, tag: 3 };
    let c = Holder { at: Id { n: 2 }, tag: 0 };
    println!("{} {} {}", a < b, c > b, a <= a);

    println!("{} {}", Ran { n: 1 }.min(Ran { n: 2 }).n, Ran { n: 1 }.max(Ran { n: 2 }).n);
    println!("{} {}", Ran { n: 5 }.clamp(Ran { n: 1 }, Ran { n: 3 }).n, Ran { n: 0 }.clamp(Ran { n: 1 }, Ran { n: 3 }).n);

    // `ne` is `eq`'s provided twin, on a hand-written impl and on a primitive.
    println!("{} {} {}", one.ne(&two), one.ne(&Id { n: 1 }), 1u8.ne(&2));
    println!("{} {}", PartialEq::ne(&one, &two), 3u8.ne(&3));
}
