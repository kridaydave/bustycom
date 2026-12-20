// kind = "pass"
// stdout = "11\n"
// exit = 0
//
// A **template call** inside a generic body, called across a crate boundary: the
// callee declares type parameters of its own, so the format carries the type
// arguments the call was checked at and the dependent mints the instantiation.
//
// The arguments are observed and not guessed — the declaring crate's checker
// settled them when it checked the body — which is what keeps this from being the
// silent wrong-value class: nothing here picks a default.
// ---
fn main() {
    println!("{}", helper::via(3u8));
}
