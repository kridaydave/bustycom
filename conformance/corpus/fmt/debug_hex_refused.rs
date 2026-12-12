// kind = "refuse"
// code = "BUSTY002"
// stdout = "1.5\ntrue\n'a'\n"
// exit = 0
//
// `{:x?}` and `{:X?}` are `Debug` with the hex hint, not `LowerHex`/`UpperHex`: the
// float, the `bool` and the `char` have no radix trait at all, and rustc 1.99 prints
// each of these. This build refuses them as a spec it cannot print yet (`BUSTY002`),
// which is the honest code for a valid program. The row exists because the checker's
// trait table once answered `E0277` here — the code a build system reads as "your
// program is invalid" — and no other case exercises a debug spec.
// ---
fn main() {
    println!("{:x?}", 1.5f64);
    println!("{:X?}", true);
    println!("{:x?}", 'a');
}
