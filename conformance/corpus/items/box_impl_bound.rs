// kind = "pass"
// stdout = "7\n7\n5\n"
// exit = 0
//
// A generic impl whose **self type is a box** answering a *bound*, not only a
// method call. `impl<T> Show for Box<T>` is reached by `b.show()` either way, and
// the first line pins that: a repair that binds the pointee for `want` while
// losing the call is a regression this case sees.
//
// The second line is the wall. `want<T: Show>(x: T)` asks `Box<Num>: Show`, a
// question about the impl header rather than about a receiver, and a build that
// files the header under the one pointee it was written with (`Box<T>`, pointee
// `T`) answers no header at all — rustc's `E0277` for a program rustc compiles.
// Reading both boxes' pointees and matching them is what closes it.
//
// The third line asks the same shape of the workspace's own rows: `Box<i64>:
// Clone` from `alloc`'s forwarding impl, one row per trait instead of one per
// trait and pointee shape. `5` and not the box's address, so a build that copied
// the wrong words cannot print the right number.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Num {
    n: i64,
}

impl Show for Num {
    fn show(&self) -> i64 {
        self.n
    }
}

impl<T> Show for Box<T> {
    fn show(&self) -> i64 {
        7
    }
}

fn want<T: Show>(x: T) -> i64 {
    x.show()
}

fn dup<T: Clone>(x: T) -> T {
    x.clone()
}

fn main() {
    let b = Box::new(Num { n: 40 });
    println!("{}", b.show());
    println!("{}", want(b));
    let n = Box::new(5i64);
    let m = dup(n);
    println!("{}", *m);
}
