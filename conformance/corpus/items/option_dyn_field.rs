// kind = "pass"
// stdout = "41 2\nfree gauge 9\n93 5\nfree gauge 4\n"
// exit = 0
//
// A trait object as an `Option` payload, both spellings anyhow's chain holds: a
// borrowed `Option<&'a (dyn Measure + 'static)>` that a `match` reads a method
// through, and an owning `Option<Box<dyn Measure + Send + Sync>>` whose object the
// `Option` releases. The payload is two words with the tag beside them, so a build
// that laid the payload out as one word misreads the tag.
//
// `Gauge` prints on drop, and the expected stream carries exactly one line per
// object: a double release prints one twice, a missing one prints neither, and a
// release through the wrong table prints the wrong number. The owned object is
// given to `read` by value, so its drop is the arm's — `free gauge 9` lands before
// the second line, as it does under rustc — and the borrowed one is freed where its
// binding is: `free gauge 4` last.
// ---
trait Measure {
    fn units(&self) -> i64;
}

struct Gauge {
    reading: i64,
}

impl Measure for Gauge {
    fn units(&self) -> i64 {
        self.reading * 10
    }
}

impl Drop for Gauge {
    fn drop(&mut self) {
        println!("free gauge {}", self.reading);
    }
}

struct Chained<'a> {
    next: Option<&'a (dyn Measure + 'static)>,
    own: i64,
}

struct Owned {
    rest: Option<Box<dyn Measure + Send + Sync>>,
    tag: i64,
}

fn walk(c: &Chained) -> i64 {
    match c.next {
        Some(next) => next.units() + c.own,
        None => c.own,
    }
}

fn read(o: Owned) -> i64 {
    match o.rest {
        Some(rest) => rest.units() + o.tag,
        None => o.tag,
    }
}

fn main() {
    let gauge = Gauge { reading: 4 };
    let linked = Chained { next: Some(&gauge), own: 1 };
    let tail = Chained { next: None, own: 2 };
    println!("{} {}", walk(&linked), walk(&tail));
    let some = Owned { rest: Some(Box::new(Gauge { reading: 9 })), tag: 3 };
    let none = Owned { rest: None, tag: 5 };
    println!("{} {}", read(some), read(none));
}
