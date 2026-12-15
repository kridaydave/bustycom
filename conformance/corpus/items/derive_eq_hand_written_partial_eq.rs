// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// `#[derive(Eq)]` beside a `PartialEq` written by hand, which is csv's
// `ByteRecord`: two records are equal when their fields are, and the position
// they were read at is not part of the answer, so no derive could have written
// that `eq`. rustc asks an `impl` of `Eq` for a `PartialEq` impl of the same
// type, not for a `#[derive(PartialEq)]` — it finds the written one and is
// satisfied. This build asked the derive list and refused a program rustc
// compiles, which is what the pair of cases here pins.
// ---
#[derive(Clone, Eq)]
struct Record {
    fields: Vec<u8>,
    pos: u64,
}

impl PartialEq for Record {
    fn eq(&self, other: &Record) -> bool {
        self.fields == other.fields
    }
}

fn main() {
    let a = Record { fields: vec![1, 2], pos: 0 };
    let b = Record { fields: vec![1, 2], pos: 9 };
    println!("{} {}", a == b, a != b);
}
