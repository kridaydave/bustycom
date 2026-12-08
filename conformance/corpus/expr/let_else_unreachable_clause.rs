// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The clause of a `let`-`else` runs when the pattern failed, and `[x]` against an
// array of one element never fails — so nothing in the clause can execute, and a
// `10 / 0` written there is not a division the program performs. rustc folds the
// block away with the arm it cannot take; this build refused the file with
// `BUSTY003` until round five. A clause the pattern can reach is still analysed:
// a `10 / 0` in the clause of a `let Some(x)` over an `Option` is `BUSTY003` here and rustc's
// `unconditional_panic`.
// ---
fn main() {
    let [x] = [1i64] else {
        let y = 10 / 0;
        let _ = y;
        return;
    };
    println!("{x}");
}
