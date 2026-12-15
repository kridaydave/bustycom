// kind = "pass"
// stdout = "2 4 10 10\n"
// exit = 0
//
// ---
// The control for `chain_closure_takes_reference.rs`: the same chains with closures
// that let the item's own type be inferred. Each `map(|x| x + 0)` reads the `&u16`
// that `iter()` hands and answers a `u16`, so the predicate and the fold below it
// are written over values; an operator is the shape both spellings take. Both
// spellings must be correct at once — a fix that passed a reference where the item
// is a value, or the reverse, would break one of the two files, which are separate
// so each can fail alone.
fn main() {
    let nums: Vec<u16> = vec![1, 2, 3, 4];
    let kept: Vec<u16> = nums.iter().map(|x| x + 0).filter(|n| n % 2 == 0).collect();
    let total = nums.iter().map(|x| x + 0).fold(0u16, |a, n| a + n);
    let sum: u16 = nums.iter().map(|x| x + 0).sum();
    println!("{} {} {} {}", kept.len(), kept[1], total, sum);
}
