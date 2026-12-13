// kind = "pass"
// stdout = "6 105 12\n5 5 210\n"
// exit = 0
//
// A trait method with a body is one an impl may leave out, and the call then runs
// the declaration's own body with `Self` bound to the implementing type. This build
// refused the declaration whole — `BUSTY002 a trait method with a default body` —
// and with no member list every impl of it reported every method it wrote as
// `E0407 … is not a member`, which is the family of 352 diagnostics serde_core
// raises.
//
// Both answers are printed so a build that ran the wrong one cannot pass: `Plain`
// overrides nothing and takes `greet`'s default (`5 + 1`) and `twice`'s
// (`6 * 2`), while `Loud` overrides `greet` (`5 + 100`) and inherits `twice`, which
// is the resolution *inside* a default body — `twice` calls `self.greet()`, and the
// call must reach `Loud`'s own method rather than the declaration's.
// ---
trait Greet {
    fn name(&self) -> u64;
    fn greet(&self) -> u64 {
        self.name() + 1
    }
    fn twice(&self) -> u64
    where
        Self: Sized,
    {
        self.greet() * 2
    }
}

struct Plain {
    v: u64,
}

struct Loud {
    v: u64,
}

impl Greet for Plain {
    fn name(&self) -> u64 {
        self.v
    }
}

impl Greet for Loud {
    fn name(&self) -> u64 {
        self.v
    }
    fn greet(&self) -> u64 {
        self.v + 100
    }
}

fn main() {
    let p = Plain { v: 5 };
    let l = Loud { v: 5 };
    println!("{} {} {}", p.greet(), l.greet(), p.twice());
    println!("{} {} {}", p.name(), l.name(), l.twice());
}
