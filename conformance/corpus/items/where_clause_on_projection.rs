// kind = "pass"
// stdout = "7\n42\n9\n3\n"
// exit = 0
//
// A `where` clause whose subject is an associated type: serde's
// `struct MapDeserializer<'de, I, E> where I: Iterator, I::Item: private::Pair`
// and the `Self::Item` an `impl` method writes. The first two name a parameter,
// so they are promises about each instantiation and are judged where the promise
// is used — never at the declaration, where `I` stands for nothing yet. The third
// is the qualified spelling of a settled projection, which the `impl` that binds
// it answers once registration is complete.
//
// The last block is the other direction: instantiating a violating type and never
// calling the guarded method is legal, so a check that refuses it at the
// declaration has over-reached.
// ---
trait Pair {
    type Key;
    fn key(&self) -> Self::Key;
}

trait It {
    type Item;
    fn next(&mut self) -> Option<Self::Item>;
}

struct Num {
    v: i64,
}

impl Pair for Num {
    type Key = i64;
    fn key(&self) -> i64 {
        self.v
    }
}

struct Once {
    used: bool,
    v: i64,
}

impl It for Once {
    type Item = Num;
    fn next(&mut self) -> Option<Num> {
        if self.used {
            return None;
        }
        self.used = true;
        Some(Num { v: self.v })
    }
}

struct MapDes<I>
where
    I: It,
    I::Item: Pair,
{
    iter: I,
}

impl<I> MapDes<I>
where
    I: It,
    I::Item: Pair,
{
    fn new(iter: I) -> MapDes<I> {
        MapDes { iter }
    }

    fn first(&mut self) -> Option<<I::Item as Pair>::Key> {
        match self.iter.next() {
            Some(item) => Some(item.key()),
            None => None,
        }
    }
}

trait Tr {
    type Item;
    fn take(&self) -> i64
    where
        Self::Item: Clone;
}

struct W;

impl Tr for W {
    type Item = i64;
    fn take(&self) -> i64
    where
        Self::Item: Clone,
    {
        42
    }
}

trait Items {
    type Item;
}

impl Items for W {
    type Item = i64;
}

fn nine() -> i64
where
    <W as Items>::Item: Clone,
{
    9
}

trait Has {
    type Item;
}

struct NoPair {
    v: i64,
}

impl Has for NoPair {
    type Item = i64;
}

struct Guarded<T: Has> {
    v: T,
}

impl<T: Has> Guarded<T>
where
    T::Item: Pair,
{
    fn key(&self) -> i64 {
        0
    }
}

fn main() {
    let mut m = MapDes::new(Once { used: false, v: 7 });
    match m.first() {
        Some(key) => println!("{}", key),
        None => println!("none"),
    }
    println!("{}", W.take());
    println!("{}", nine());
    let built = Guarded::<NoPair> { v: NoPair { v: 3 } };
    println!("{}", built.v.v);
}
