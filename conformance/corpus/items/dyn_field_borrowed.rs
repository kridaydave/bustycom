// kind = "pass"
// stdout = "41\n291\n60\n"
// exit = 0
//
// Three fields of trait-object type in one file, each a different spelling: a
// `Box<dyn Measure + Send + Sync>` owning its object, a `&'a (dyn Measure +
// 'static)` borrowed with a lifetime, and a plain `&'a dyn Measure`. The first is
// a two-word pair the struct lays out in place; the two borrowed fields are two
// words each, not one, because a borrowed object is its address beside its table.
//
// `difference` multiplies the first field's answer by ten and subtracts the
// second's, so swapping which object each field holds changes the output
// (`291` against `60`): a build that dispatched one table for both fields, or
// that read the second word of a borrowed object as one, cannot print both.
// ---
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
    primary: Box<dyn Measure + Send + Sync>,
    label: i64,
}

struct Row<'a> {
    gauge: &'a (dyn Measure + 'static),
    dial: &'a dyn Measure,
}

fn total(p: &Panel) -> i64 {
    p.primary.units() + p.label
}

fn difference(r: &Row) -> i64 {
    r.gauge.units() * 10 - r.dial.units()
}

fn main() {
    let panel = Panel { primary: Box::new(Gauge { reading: 4 }), label: 1 };
    println!("{}", total(&panel));
    let gauge = Gauge { reading: 3 };
    let dial = Dial { degrees: 8 };
    let row = Row { gauge: &gauge, dial: &dial };
    println!("{}", difference(&row));
    let row2 = Row { gauge: &dial, dial: &gauge };
    println!("{}", difference(&row2));
}
