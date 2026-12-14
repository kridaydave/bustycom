// kind = "pass"
// stdout = "40 10\n9 9\n"
// exit = 0
//
// A `Deref` impl whose `Target` binding names the unsized object itself, with a
// `Send + Sync` bound list: the one place a bare `dyn Trait` may be named, because
// rustc's `Deref::Target` is `?Sized`. The impl holds the object behind a
// `&'static (dyn Measure + Send + Sync)`, so a borrow of `Self::Target` is that
// same fat pair and the binding is the object's own row, not a pointer to it.
//
// Two concrete types are swapped between two holders in both lines, so a build
// that read the alias as one type's table — or that handed back the holder's
// word rather than the object's — cannot print both lines.
// ---
use core::ops::Deref;

trait Measure {
    fn units(&self) -> i64;
}

struct Gauge {
    reading: i64,
}

struct Dial {
    degrees: i64,
}

impl Measure for Gauge {
    fn units(&self) -> i64 {
        self.reading * 10
    }
}

impl Measure for Dial {
    fn units(&self) -> i64 {
        self.degrees + 1
    }
}

struct Panel {
    label: i64,
    inner: &'static (dyn Measure + Send + Sync),
}

impl Deref for Panel {
    type Target = dyn Measure + Send + Sync;

    fn deref(&self) -> &Self::Target {
        self.inner
    }
}

static GAUGE: Gauge = Gauge { reading: 4 };
static DIAL: Dial = Dial { degrees: 8 };

fn main() {
    let first = Panel { label: 1, inner: &GAUGE };
    println!("{} {}", first.deref().units(), first.label * 10);
    let second = Panel { label: 2, inner: &DIAL };
    println!("{} {}", second.deref().units(), first.label + second.label + 6);
}
