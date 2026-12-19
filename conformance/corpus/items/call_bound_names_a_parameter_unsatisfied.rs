// kind = "error"
// code = "E0277"
//
// The negative beside `call_bound_names_a_parameter.rs`: the same blanket row, asked
// by an impl whose own parameter is settled by *its* call bound — and whose output
// carries no `Token`, so the row's `T: Token` is a bound that genuinely is not met.
// Reading the output type out of the signature must not accept it.
//
// The obligation is the same one that case closes, so the pair is the proof that the
// read is a *reading* and not a blanket acceptance: `T` is `u8` here, `u8` is not
// `Token`, and the call `outer(|_: Marker| 1u8)` does not compile.
// ---
trait Token: Copy {}

trait Sealed {}

struct Marker;

impl<F: Copy + FnOnce(Marker) -> T, T: Token> Sealed for F {}

fn outer<F: Copy + FnOnce(Marker) -> T, T: Copy>(_f: F)
where
    F: Sealed,
{
}

fn main() {
    outer(|_: Marker| 1u8);
}
