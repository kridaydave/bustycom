// kind = "pass"
// stdout = "42\n44\n"
// exit = 0
//
// `DerefMut` alongside `Deref`: a `&mut self` method is reached through the
// mutable dereference, so the write lands in the wrapper's own field.
// ---
struct Meters {
    value: i64,
}

impl Meters {
    fn doubled(&self) -> i64 {
        self.value * 2
    }

    fn bump(&mut self) {
        self.value = self.value + 1;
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

impl std::ops::DerefMut for Trip {
    fn deref_mut(&mut self) -> &mut Meters {
        &mut self.distance
    }
}

fn main() {
    let mut t = Trip { distance: Meters { value: 21 } };
    println!("{}", t.doubled());
    t.bump();
    println!("{}", t.doubled());
}
