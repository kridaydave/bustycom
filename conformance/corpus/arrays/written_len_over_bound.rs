// kind = "refuse"
// stdout = "0\n"
// exit = 0
// code = "BUSTY002"
//
// The written-length bound beside the raised repeat bound in `large_byte_repeat.rs`:
// the same 70000-element array is refused when its length is *written* on the binding
// and accepted when only a repeat's count carries it (`[0u8; 524288]`). rustc builds
// both, so the pairing is what pins that the repeat allowance did not quietly lift the
// bound a literal list, an annotation, a field or a signature is held to.
// ---
fn main() {
    let a: [u8; 70000] = [0; 70000];
    println!("{}", a[0]);
}
