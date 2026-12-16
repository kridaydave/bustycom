// kind = "refuse"
// stdout = "42\n"
// exit = 0
// code = "BUSTY002"
//
// A method reached through a user `Deref` on a receiver that is a `&` reference to
// the wrapper: `t.doubled()` with `t: &Trip`. rustc runs the wrapper's `deref` and
// the target's method; this build refused it by name rather than lowering it,
// because the level's `deref` call was handed the reference value and read the
// pointer itself as the wrapper's first field (the owned wrapper, above, is the
// shape it lowers and the one `deref_dyn_target_method` proves).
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
