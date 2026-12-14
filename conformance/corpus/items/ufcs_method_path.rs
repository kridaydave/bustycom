// kind = "pass"
// stdout = "3\n10\n9\n6\n"
// exit = 0
//
// A method called through its type's own path: `S::go(&s, 2)` is rustc's
// `s.go(2)`, with the first argument as the receiver. The build resolved a
// qualified call only among associated functions — the lookup filtered on "no
// receiver" — so every method on a type was `E0599 no function or associated item
// named …` through this spelling, and the `"it is a method and needs a receiver"`
// arm written for the answer could never fire, which is how the wall reads as a
// missing name rather than as the wrong table.
//
// The four lines are the four receiver shapes:
//
// 1. `&s` through a local — a place, borrowed for the call;
// 2. `S::take(s)` — a by-value receiver, the argument moved exactly once;
// 3. `&S { n: 4 }` — a temporary receiver, which is the borrow of a slot that
//    outlives the call and is not refused here;
// 4. `&S { n: 6 }` with no other argument, the shape that first failed.
//
// The qualifier still has to be the receiver's type: `A::go(&b)` for a `b: B` is
// refused, which is rustc's own answer for it.
// ---
struct S {
    n: u8,
}

impl S {
    fn go(&self, k: u8) -> u8 {
        self.n + k
    }

    fn take(self) -> u8 {
        self.n * 10
    }

    fn unit(&self) -> u8 {
        self.n
    }
}

fn main() {
    let s = S { n: 1 };
    println!("{}", S::go(&s, 2));
    println!("{}", S::take(s));
    println!("{}", S::go(&S { n: 4 }, 5));
    println!("{}", S::unit(&S { n: 6 }));
}
