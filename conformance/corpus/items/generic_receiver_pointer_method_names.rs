// kind = "pass"
// stdout = "7 6 77\n"
// exit = 0
// ---
// `add`, `write` and `is_null` are also raw pointer methods, and the arms that
// answer them read the receiver to find out whether it is one. A generic
// receiver is not, and reading it there must not cost the caller its value: every
// one of these calls takes `self` by value and is the only read of it.
trait Arithmetic {
    fn add(self, n: i64) -> i64;
}

trait Writer {
    fn write(self, n: i64) -> i64;
}

trait Nullish {
    fn is_null(self) -> i64;
}

impl Arithmetic for u8 {
    fn add(self, n: i64) -> i64 {
        self as i64 + n
    }
}

impl Writer for u8 {
    fn write(self, n: i64) -> i64 {
        self as i64 + n + 1
    }
}

impl Nullish for u8 {
    fn is_null(self) -> i64 {
        77
    }
}

fn sum<T: Arithmetic>(v: T, n: i64) -> i64 {
    v.add(n)
}

fn store<T: Writer>(v: T, n: i64) -> i64 {
    v.write(n)
}

fn empty<T: Nullish>(v: T) -> i64 {
    v.is_null()
}

fn main() {
    println!("{} {} {}", sum(3u8, 4), store(2u8, 3), empty(1u8));
}
