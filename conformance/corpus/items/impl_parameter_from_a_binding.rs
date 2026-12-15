// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// An `impl` parameter that only a *binding* determines. serde_core's `SeqDeserializer`
// impl reads `I: Iterator<Item, T>` (with a colon before `T`): it names `T` nowhere in
// the self type, so the header settles `I` and `E` and leaves `T` empty. Reading an
// empty slot as refuted is what refused four rows of that crate — the row was thrown
// away at `T`'s bounds, not because `T` was unknown but because nothing looked at what
// `I` binds.
//
// Both directions the selection needs are here: the impl below asks `SeqDs<I, E>:
// Deser` of its *own* parameter (`reflexive`), where `T` comes back from the asker's
// pin, and the carrier `Vec<i64>` underneath it, where `T` is the item a `for` loop
// binds — `IntoIterator`'s declaration says `IntoIter`'s `Item` is `Self::Item`, and
// `Vec<i64>`'s item is `i64`.
// ---
trait Err {
    fn e(&self) -> i64;
}

impl Err for i64 {
    fn e(&self) -> i64 {
        0
    }
}

trait Deser<'de> {
    type Error;
}

struct SeqDs<I, E> {
    it: I,
    e: E,
}

impl<'de, I, T, E> Deser<'de> for SeqDs<I, E>
where
    I: Iterator<Item = T>,
    T: Err,
    E: Err,
{
    type Error = E;
}

trait IntoDeser<'de, E> {
    type Deserializer: Deser<'de, Error = E>;
}

impl<'de, I, T, E> IntoDeser<'de, E> for SeqDs<I, E>
where
    I: Iterator<Item = T>,
    T: Err,
    E: Err,
{
    type Deserializer = Self;
}

impl<'de, E> IntoDeser<'de, E> for Vec<i64>
where
    E: Err,
{
    type Deserializer = SeqDs<<Vec<i64> as IntoIterator>::IntoIter, E>;
}

fn main() {
    let v = vec![1i64, 2, 3];
    let mut n = 0i64;
    for x in v {
        n += x;
    }
    println!("{}", n + 1);
}
