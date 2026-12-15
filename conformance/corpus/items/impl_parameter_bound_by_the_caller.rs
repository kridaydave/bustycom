// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The other direction of the same rule: the parameter a binding determines is
// already *bound* at the selection — `S<<Vec<u8> as IntoIterator>::IntoIter, u8>` pins
// `T` to `u8` — and the argument's binding agrees with it, so the row applies.
//
// A build that filled the slot from its own argument while a caller had already pinned
// it, or that skipped the comparison, would accept the disagreement the sibling case
// refuses; this one holds only because `Vec<u8>`'s item and the written `u8` are the
// same type.
// ---
trait Show {
    fn s(&self) -> i64;
}

impl Show for u8 {
    fn s(&self) -> i64 {
        1
    }
}

trait Marked {
    fn m(&self) -> i64 {
        5
    }
}

struct S<I, T> {
    i: I,
    t: T,
}

impl<I, T> Marked for S<I, T>
where
    I: Iterator<Item = T>,
    T: Show,
{
}

trait Holder {
    type Out: Marked;
}

impl Holder for Vec<u8> {
    type Out = S<<Vec<u8> as IntoIterator>::IntoIter, u8>;
}

fn main() {
    let v = vec![1i64, 2, 3];
    let mut n = 0i64;
    for x in v {
        n += x;
    }
    println!("{}", n + 1);
}
