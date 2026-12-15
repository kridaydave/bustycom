// kind = "pass"
// stdout = "2 4 9\n2\na\nb\n0\n"
// exit = 0
// ---
// An alias of a struct whose own field is another alias: `type Bytes = Bag<u8>`
// where `Bag<T>`'s field is `Slot<T>`, and `alloc::vec::IntoIter` — itself an
// alias to the vector — behind the same shape. Both fixpoints used to stop at each
// other, and the instantiation was refused as "a type declared without a layout
// this build can build"; that is `proc-macro2`'s `RcVecIntoIter` behind
// `type TokenTreeIter` (`src/rcvec.rs:21`, `src/fallback.rs:314`).
extern crate alloc;

type Slot<T> = Vec<T>;

struct Bag<T> {
    inner: Slot<T>,
}

type Bytes = Bag<u8>;

struct Walk<T> {
    inner: alloc::vec::IntoIter<T>,
}

type Tree = Walk<char>;

fn main() {
    let mut b: Bytes = Bag { inner: Vec::new() };
    b.inner.push(4u8);
    b.inner.push(9u8);
    println!("{} {} {}", b.inner.len(), b.inner[0], b.inner[1]);

    let mut v: Vec<char> = Vec::new();
    v.push('a');
    v.push('b');
    let mut t: Tree = Walk { inner: v.into_iter() };
    println!("{}", t.inner.len());
    let mut n = 0;
    loop {
        match t.inner.next() {
            Some(c) => println!("{}", c),
            None => break,
        }
    }
    println!("{}", n);
}
