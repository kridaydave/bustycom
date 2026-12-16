// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A method reached through a user `Deref` on a receiver that is a `&` reference to
// the wrapper: `t.doubled()` with `t: &Trip`. The level's `deref` call reborrows the
// receiver (`&*t`), so the target's method reads the wrapper's own field; the value
// printed back proves the read did not land on the reference's own bytes. The row
// was written as a `BUSTY002` refusal against master `742301d2`, whose deref level
// borrowed the reference (`&t`) and answered an address instead of `42`; #1190's
// reborrow landed the same night, and the row is promoted in place rather than
// renamed or deleted.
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

fn take(t: &Trip) -> i64 {
    t.doubled()
}

fn main() {
    let t = Trip { distance: Meters { value: 21 } };
    println!("{}", take(&t));
}
