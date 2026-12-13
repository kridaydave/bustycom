// kind = "pass"
// stdout = "(\"z\", 9)\n((\"a\", 1), (\"b\", 2))\nSome((\"c\", 3))\n[\"d\", \"e\"]\n"
// exit = 0
//
// TLDR: printing a tuple that holds a `String` prints it and the `String` is
// freed exactly once.
//
// The payload printer copied the value it printed into a temporary, and since a
// statement releases what it owns, that copy released the buffer the tuple still
// held. The tuple's own glue then released it again: the program aborted with
// `free(): double free detected in tcache 2` before printing anything at all.
// The release was correct — a tuple does give up its members — and no gate we
// own could see the print path holding a second owner, which is why this row
// exists and why it is a *pass* row rather than a diagnostic: the failure was a
// crash, not a refusal.
//
// Clearing the copy's drop flag does not fix it — the release on that path does
// not consult the flag — so the printer reads the field where it lives instead,
// through the same place walk that names the inner tuple in the nested case.
// The element order, the nested tuple and the `Option`/`Vec` shapes are here
// because each one reaches a different arm of that walk.
// ---
fn main() {
    let t = ("z".to_string(), 9);
    println!("{:?}", t);
    let nested = (("a".to_string(), 1), ("b".to_string(), 2));
    println!("{:?}", nested);
    let o = Some(("c".to_string(), 3));
    println!("{:?}", o);
    let v = vec!["d".to_string(), "e".to_string()];
    println!("{:?}", v);
}
