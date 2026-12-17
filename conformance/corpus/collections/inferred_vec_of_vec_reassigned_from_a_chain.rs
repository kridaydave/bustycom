// kind = "pass"
// stdout = "21121\n"
// exit = 0
//
// The `Vec<Vec<u8>>` control beside `expr/assign_chain_to_inferred_binding.rs`: the
// same inferred binding reassigned from a chain, with an element that is itself a
// `Vec`, so the demand the position hands down is a nested one and the item the
// chain carries has to settle to it.
//
// `skip(0)` is what keeps the chain a chain — `nums.into_iter()` alone answers the
// shipped `alloc::vec::IntoIter<Vec<u8>>` — and the answer is order-dependent on
// purpose: the digits are each row's length in the order the rows come out, so a
// lowering that reorders either walk prints a different number. Both walk lengths
// are the source's own, so no element is copied out of a sequence that still owns
// it.
// ---
fn main() {
    let nums = vec![vec![1u8, 2], vec![3u8]];
    let mut rows = nums.into_iter().skip(0);
    let mut total = 0usize;
    while let Some(row) = rows.next() {
        total = total * 10 + row.len();
    }
    rows = vec![vec![4u8], vec![5u8, 6], vec![7u8]].into_iter().skip(0);
    while let Some(row) = rows.next() {
        total = total * 10 + row.len();
    }
    println!("{}", total);
}
