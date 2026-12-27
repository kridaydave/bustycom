// kind = "pass"
// stdout = "mark 9\n"
// exit = 0
//
// A `where` clause whose subject is built from more than one type parameter:
// syn's `where slice::Iter<'a, (T, P)>: TrivialDrop` is the shape. The predicate
// is judged under the whole argument list at each instantiation, so which
// parameter's clause list carries it changes nothing about the question asked.
// ---
trait Marker {
    fn mark(&self) -> i64;
}

struct Pair<A, B> {
    a: A,
    b: B,
}

impl<A, B> Marker for Pair<A, B> {
    fn mark(&self) -> i64 {
        9
    }
}

struct Wrapped<A, B> {
    p: Pair<A, B>,
}

impl<A, B> Wrapped<A, B>
where
    Pair<A, B>: Marker,
{
    fn mark(&self) -> i64 {
        self.p.mark()
    }
}

fn main() {
    let w = Wrapped { p: Pair { a: 1i64, b: 2i64 } };
    println!("mark {}", w.mark());
}
