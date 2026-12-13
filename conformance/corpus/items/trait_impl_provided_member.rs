// kind = "pass"
// stdout = "7\ntrue\ntrue\n"
// exit = 0
// ---
//
// A legal impl is not refused by the member check. The first trait declares a
// method and a constant and the impl writes exactly those; the second impl
// overrides `PartialEq`'s `ne`, which rustc provides from `eq` with a body and
// which an impl may still write — a defaulted method is a member of its trait,
// so neither `ne` nor the constant is read as a name the trait does not have.
trait Counted {
    const STEP: usize;
    fn next_value(&self) -> usize;
}

struct Tally {
    base: usize,
}

impl Counted for Tally {
    const STEP: usize = 3;

    fn next_value(&self) -> usize {
        self.base + Tally::STEP
    }
}

impl PartialEq for Tally {
    fn eq(&self, other: &Tally) -> bool {
        self.base == other.base
    }

    fn ne(&self, other: &Tally) -> bool {
        self.base != other.base
    }
}

fn main() {
    let a = Tally { base: 4 };
    println!("{}", a.next_value());
    println!("{}", a == Tally { base: 4 });
    println!("{}", a != Tally { base: 5 });
}
