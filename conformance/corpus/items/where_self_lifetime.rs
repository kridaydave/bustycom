// kind = "pass"
// stdout = "3\n1\n2\n3\n"
// exit = 0
//
// `where Self: 'a` is a promise about what the implementing type may borrow, and
// this build tracks no lifetimes — the same promise on a parameter (`T: 'a`) has
// been erased rather than judged since the lifetime round. The clause was refused
// on `Self` alone ("a `where` clause on `Self`"), which is eight of clap_builder's
// refusals: `impl<'a, T> Iterator for OccurrencesRef<'a, T> where Self: 'a`.
//
// A *trait* bound on `Self` is still refused, because that one is a predicate this
// build could judge and chooses not to guess at. The shapes here are the three an
// iterator impl writes: `where Self: 'a` on `Iterator`, on `DoubleEndedIterator`
// and on `ExactSizeIterator`. The walk prints its remaining length and then its
// items in order, so a build that dropped the impl rather than the clause would
// print nothing at all.
// ---
struct Walk<'a, T> {
    data: &'a [T],
    at: usize,
}

impl<'a, T> Iterator for Walk<'a, T>
where
    Self: 'a,
{
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        if self.at >= self.data.len() {
            return None;
        }
        let item = &self.data[self.at];
        self.at += 1;
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.data.len() - self.at, Some(self.data.len() - self.at))
    }
}

impl<'a, T> DoubleEndedIterator for Walk<'a, T>
where
    Self: 'a,
{
    fn next_back(&mut self) -> Option<&'a T> {
        if self.at >= self.data.len() {
            return None;
        }
        let item = &self.data[self.data.len() - 1];
        None.or(Some(item))
    }
}

impl<'a, T> ExactSizeIterator for Walk<'a, T> where Self: 'a {}

fn main() {
    let data = [1, 2, 3];
    let mut walk = Walk { data: &data, at: 0 };
    println!("{}", walk.len());
    while let Some(item) = walk.next() {
        println!("{}", item);
    }
}
