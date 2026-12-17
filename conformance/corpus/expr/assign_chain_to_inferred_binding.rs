// kind = "pass"
// stdout = "574 1\n"
// exit = 0
//
// A chain assigned to a binding whose `let` wrote no type is a program rustc runs:
// `let mut bytes = s.bytes().enumerate();` makes `bytes` an
// `Enumerate<Bytes<'_>>`, and `bytes = s.bytes().enumerate();` puts a second one
// where the first was — the two types are the same iterator, so nothing mismatches.
//
// This build materialises a chain into the `Vec` it walks, so the binding's
// inferred type *is* a `Vec`, and the assignment handed that `Vec` down as the
// expected type. The rule that a chain demanded as a collection is `E0308` (see
// `errors/into_iter_map_vec_annotation.rs`) read the build's own materialisation as
// the demand and refused the reset — proc-macro2 1.0.107's first refusal in file
// order, at `parse.rs:462:29`, where `cooked_byte_string` restarts its walk. The
// demand is a type the program *wrote* or it is nothing; an inferred binding's type
// is its initialiser's, which is why `Checker::materialised_locals` exists.
//
// The reset has to run, not only typecheck: the second walk re-reads the same four
// bytes, so the answer is the first walk's total plus the second's, and the restart
// happens once because `restarted` is set before the chain is rebuilt.
// ---
fn main() {
    let s = "aXbc".to_string();
    let mut bytes = s.bytes().enumerate();
    let mut total = 0usize;
    let mut restarted = 0;
    while let Some((offset, b)) = bytes.next() {
        total += offset + b as usize;
        if b == b'X' && restarted == 0 {
            restarted = 1;
            bytes = s.bytes().enumerate();
        }
    }
    println!("{} {}", total, restarted);
}
