// kind = "pass"
// stdout = "Equal 1\n"
// exit = 0
//
// `cmp` asks two questions — is the receiver below the argument, and is it above —
// and both are questions about the *same* value. A receiver written as a call must
// therefore run once: this program bumps a counter inside the receiver and prints
// the counter, so a lowering that built the `<` and the `>` trees from one
// expression each prints `Equal 2` and a different answer.
//
// rustc answers `Equal 1`; the operator form `build(&mut calls) < vec![1u8]` reads
// its receiver once for the same reason.
// ---
fn build(calls: &mut u32) -> Vec<u8> {
    *calls += 1;
    vec![1u8]
}

fn main() {
    let mut calls = 0u32;
    let order = build(&mut calls).cmp(&vec![1u8]);
    println!("{:?} {}", order, calls);
}
