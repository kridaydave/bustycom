// kind = "pass"
// stdout = "7 40\n"
// exit = 0
//
// A `Box<dyn Trait>` held by value in a struct field: the object is a two-word
// fat pointer (address beside its table) that the struct lays out in place, and
// the call through the field reads that field's table. The field sits beside a
// scalar so the row also proves the box is not the struct's only word — a build
// that treated `Box<dyn T>` as one word would misplace `label`.
//
// The call names the trait's method on the field's owner, `panel.primary.units()`,
// which is the shape an error payload behind a box takes: the object is reached
// through the containing value, not a bare binding.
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

struct Panel {
    primary: Box<dyn Measure>,
    label: i64,
}

fn main() {
    let panel = Panel { primary: Box::new(Gauge { reading: 4 }), label: 7 };
    println!("{} {}", panel.label, panel.primary.units());
}
