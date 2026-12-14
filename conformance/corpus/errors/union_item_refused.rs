// kind = "pass"
// stdout = ""
// exit = 0
//
// A `union` named by another item's signature and read through a reference: the
// name resolves, the `unsafe` block is honoured and the field read is the value.
// This began as a refusal case — the union item was unimplemented, and the refusal
// was the sentence the program got even though the union was only *named* here —
// and the item is a compiled surface now, so it is a `pass` row: a build that
// dropped the item again would fail on `read`'s parameter with `E0425 cannot find
// type `Bits`` and print nothing, which this row can see.
// ---
union Bits {
    whole: u64,
}

fn read(b: &Bits) -> u64 {
    unsafe { b.whole }
}

fn main() {
    let bits = Bits { whole: 7 };
    let _ = read(&bits);
}
