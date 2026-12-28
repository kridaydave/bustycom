// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `Extend<Pair<T, P>>` is picked from the iterator's concrete item type rather
// than the other `Extend<T>` impl on the same punctuated type
// ---
struct Pair<T, P> {
    t: T,
    p: P,
}
struct Iter<T, P> {
    v: Vec<(T, P)>,
}
impl<T, P> Iterator for Iter<T, P> {
    type Item = Pair<T, P>;
    fn next(&mut self) -> Option<Pair<T, P>> {
        self.v.pop().map(|(t, p)| Pair { t, p })
    }
}
struct Pun<T, P> {
    items: Vec<T>,
    mark: core::marker::PhantomData<P>,
}
impl<T, P> Extend<T> for Pun<T, P> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, it: I) {
        for x in it {
            self.items.push(x);
        }
    }
}
impl<T, P> Extend<Pair<T, P>> for Pun<T, P> {
    fn extend<I: IntoIterator<Item = Pair<T, P>>>(&mut self, it: I) {
        for x in it {
            self.items.push(x.t);
        }
    }
}
fn main() {
    let mut p: Pun<u8, u8> = Pun { items: Vec::new(), mark: core::marker::PhantomData };
    let it = Iter { v: vec![(1u8, 2u8)] };
    p.extend(it);
    println!("{}", p.items.len());
}
