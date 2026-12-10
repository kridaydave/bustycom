// A trait whose parameter is not `Self`: the declaration itself, an impl at a
// concrete argument, an impl whose argument is the block's own parameter
// (`impl<K: Mirror> Carrier<K> for Tally`), a call through a bound that names
// the argument (`C: Push<u8>`), a bound whose argument is another parameter of
// the same function (`C: Carrier<K>`), and a trait parameter carrying a bound of
// its own (`trait Carrier<K: Mirror>`).
trait Push<T> {
    fn push(&mut self, value: T);
}

trait Mirror {
    fn mark(&self) -> i64;
}

trait Carrier<K: Mirror> {
    fn carry(&self, key: &K) -> i64;
}

struct Bytes {
    n: i64,
}

struct Tally {
    total: i64,
}

struct Plain {
    n: i64,
}

impl Mirror for Plain {
    fn mark(&self) -> i64 {
        self.n + 5
    }
}

impl Push<u8> for Bytes {
    fn push(&mut self, value: u8) {
        self.n = self.n * 10 + value as i64;
    }
}

impl Push<i32> for Tally {
    fn push(&mut self, value: i32) {
        self.total = self.total + value as i64;
    }
}

impl<K: Mirror> Carrier<K> for Tally {
    fn carry(&self, key: &K) -> i64 {
        self.total + key.mark()
    }
}

fn two<C: Push<u8>>(c: &mut C) {
    c.push(1);
    c.push(2);
}

fn add<C: Push<i32>>(c: &mut C, value: i32) {
    c.push(value);
}

fn combine<K: Mirror, C: Carrier<K>>(key: &K, c: C) -> i64 {
    c.carry(key)
}

fn main() {
    let mut bytes = Bytes { n: 0 };
    two(&mut bytes);
    println!("{}", bytes.n);

    let mut tally = Tally { total: 1 };
    add(&mut tally, 4);
    println!("{}", tally.total);

    let key = Plain { n: 0 };
    let sealed = Tally { total: 40 };
    println!("{}", combine(&key, sealed));
}
