// kind = "pass"
// stdout = "7 3\n"
// exit = 0
//
// `#[diagnostic::on_unimplemented(...)]` is the one attribute serde_core 1.0.230
// writes on every trait it declares (through its `crate_root!()` macro, so the
// refusal that stopped it pointed at a macro-generated line). It carries the text
// a *failed bound* prints and decides nothing the program does, so it is accepted
// here and said out loud: the payload is read, checked against the trait's
// parameters, and applied at the failure site (`items/diagnostic_on_unimplemented_bound.rs`,
// where a bound that does not hold prints it). Here every bound holds, so the only
// thing that could show is nothing: the program prints `7 3`, exactly as rustc does.
//
// What is pinned is that the payload is READ, not merely tolerated, and that
// carrying it decides no program: `message` with `{Self}` and with a generic
// parameter (`{K}` on `Carrier`), a `label`, and `note` written twice — the four
// options rustc's grammar has — and the program runs to the same `7 3` rustc
// prints. A build that dropped the attribute as an
// unknown name refused the crate at its declaration instead; the refusals that
// stay are the two beside this case (an unknown member of the namespace, and a
// payload outside that grammar).
// ---
#[diagnostic::on_unimplemented(
    message = "the trait bound `{Self}: Greet` is not satisfied",
    label = "`{Self}` is not a greeter",
    note = "for local types consider adding `#[derive(Greet)]` to your `{Self}` type",
    note = "for types from other crates check whether the crate offers a `Greet` feature flag",
)]
pub trait Greet {
    fn greet(&self) -> u8;
}

#[diagnostic::on_unimplemented(message = "`{Self}` cannot carry a `{K}`")]
pub trait Carrier<K> {
    fn carry(&self) -> u8;
}

pub struct S;

impl Greet for S {
    fn greet(&self) -> u8 {
        7
    }
}

impl Carrier<u8> for S {
    fn carry(&self) -> u8 {
        3
    }
}

fn main() {
    println!("{} {}", S.greet(), S.carry());
}
