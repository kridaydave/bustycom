// kind = "pass"
// stdout = "5\n15\n5\n5\n5\n4\n9\n"
// exit = 0
// ---
// A method read as a value. `S::get` for `fn get(&self)` is a function item
// whose first parameter is the receiver the method declared, so it is stored,
// called, and passed where a `fn(&S) -> i64` is wanted; a receiver taken by
// value makes the item's first parameter the struct. memchr writes the shape
// this exists for at `src/arch/generic/memchr.rs:154`:
// `<<V as Vector>::Eq as CmpEq>::Mask::first_offset`, a method of an associated
// type reached through a doubly-qualified path.
//
// `value.method` is *not* this shape — rustc's E0615 says a method is not a
// field — and a generic method's address is one instantiation's, which a
// written name does not settle. Both boundaries are their own corpus cases.
trait Get {
    fn get(&self) -> i64;
}

struct S {
    n: i64,
}

impl Get for S {
    fn get(&self) -> i64 {
        self.n
    }
}

impl S {
    fn bump(&mut self, by: i64) -> i64 {
        self.n = self.n + by;
        self.n
    }

    fn add(&self, by: i64) -> i64 {
        self.n + by
    }

    fn into_n(self) -> i64 {
        self.n
    }
}

trait Word {
    fn word(self) -> usize;
}

impl Word for u16 {
    fn word(self) -> usize {
        self as usize
    }
}

fn apply(f: fn(&S) -> i64, s: &S) -> i64 {
    f(s)
}

fn getter() -> fn(&S) -> i64 {
    S::get
}

fn main() {
    let mut s = S { n: 3 };
    let bump = S::bump;
    println!("{}", bump(&mut s, 2));
    let add = S::add;
    println!("{}", add(&s, 10));
    println!("{}", apply(S::get, &s));
    println!("{}", apply(<S as Get>::get, &s));
    println!("{}", getter()(&s));
    let into_n = S::into_n;
    println!("{}", into_n(S { n: 4 }));
    let word = u16::word;
    println!("{}", word(9));
}
