// kind = "pass"
// stdout = "Some(1)\nSome(2)\nNone\n"
// exit = 0
//
// `where Self: 'a` on a *trait declaration* — the impl-header clause was erased in
// #1249 and the declaration's own header is a separate site, which refused the
// whole trait with "a `where` clause is not implemented in this build". This build
// folds a trait's `where` clause into no parameter row, so a clause it would have
// to *judge* still refuses (`trait Show<T> where T: Clone` is the shape); a clause
// that is only a lifetime promise is erased, as the same promise on a parameter
// (`T: 'a`) and on an impl header already is.
//
// `BorrowedWalk` states the promise the way a borrowed iterator does, and the walk
// prints `None` on the third turn so an impl that stopped one item early or late
// would change the last line rather than passing quietly.
// ---
trait BorrowedWalk<'a, T>
where
    Self: 'a,
{
    fn next(&mut self) -> Option<&'a T>;
}

struct Walk<'a, T> {
    data: &'a [T],
    at: usize,
}

impl<'a, T> BorrowedWalk<'a, T> for Walk<'a, T>
where
    Self: 'a,
{
    fn next(&mut self) -> Option<&'a T> {
        if self.at >= self.data.len() {
            return None;
        }
        let item = &self.data[self.at];
        self.at += 1;
        Some(item)
    }
}

fn main() {
    let data = [1, 2];
    let mut walk = Walk { data: &data, at: 0 };
    println!("{:?}", walk.next());
    println!("{:?}", walk.next());
    println!("{:?}", walk.next());
}
