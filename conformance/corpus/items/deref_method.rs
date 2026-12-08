// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A user `Deref` impl: the method is not on the wrapper, so the call walks one
// dereference level through the wrapper's own `deref`.
// ---
struct Meters {
    value: i64,
}

impl Meters {
    fn doubled(&self) -> i64 {
        self.value * 2
    }
}

struct Trip {
    distance: Meters,
}

impl std::ops::Deref for Trip {
    type Target = Meters;

    fn deref(&self) -> &Meters {
        &self.distance
    }
}

fn main() {
    let t = Trip { distance: Meters { value: 21 } };
    println!("{}", t.doubled());
}
