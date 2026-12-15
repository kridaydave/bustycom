// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// A by-value bound through a collection: `Seq<I, E>: Des` holds for an `I` that is
// `Iterator<Item = T>`, and the impl below binds `type Deserializer` to
// `Seq<<BTreeSet<T> as IntoIterator>::IntoIter, E>`, so the declaration check owes
// `BTreeSet<T>: IntoIterator` and its `IntoIter`'s item. serde_core writes this
// exact shape four times (`BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`) and the
// build refused all four while the same shape over `Vec<T>` was answered, because
// the item of a shipped collection is a fact about the container and had no
// `builtin_iter_item` row to be read from. The `Vec` arm is the same bound through
// a collection this build iterates, and it runs.
use std::collections::BTreeSet;
use std::marker::PhantomData;

struct E;
trait Err {}
impl Err for E {}

trait Des<'de> {
    type Error;
}
trait IntoDes<'de, El> {
    type Deserializer: Des<'de, Error = El>;
    fn into_des(self) -> Self::Deserializer;
}

struct Seq<I, El> {
    iter: I,
    marker: PhantomData<El>,
}

impl<'de, I, T, El> Des<'de> for Seq<I, El>
where
    I: Iterator<Item = T>,
    T: IntoDes<'de, El>,
    El: Err,
{
    type Error = El;
}

impl<'de, T, El> IntoDes<'de, El> for BTreeSet<T>
where
    T: IntoDes<'de, El> + Ord,
    El: Err,
{
    type Deserializer = Seq<<Self as IntoIterator>::IntoIter, El>;
    fn into_des(self) -> Self::Deserializer {
        loop {}
    }
}

fn count<I, T>(iter: I) -> i64
where
    I: Iterator<Item = T>,
{
    let mut n = 0;
    for _item in iter {
        n += 1;
    }
    n
}

fn main() {
    let values: Vec<i64> = vec![10, 20, 30];
    println!("{}", count(values.into_iter()));
}
