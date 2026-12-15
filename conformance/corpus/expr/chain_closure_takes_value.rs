// kind = "pass"
// stdout = "2 4 10 10\n"
// exit = 0
//
// ---
// The control for `chain_closure_takes_reference.rs`: the same chains with closures
// that take the item by value, which is this build's own model and which rustc
// accepts too (`filter(|n| n % 2 == 0)` over `u16` items needs the `&T` operator
// impls core has). Both spellings must be correct at once — a fix that passed a
// reference to *every* closure would break this one, and the two cases are separate
// files so each can fail alone.
fn main() {
    let nums: Vec<u16> = vec![1, 2, 3, 4];
    let kept: Vec<u16> = nums.iter().map(|x| x + 0).filter(|n| n % 2 == 0).collect();
    let total = nums.iter().map(|x| x + 0).fold(0u16, |a, n| a + n);
    let sum: u16 = nums.iter().map(|x| x + 0).sum();
    println!("{} {} {} {}", kept.len(), kept[1], total, sum);
}
