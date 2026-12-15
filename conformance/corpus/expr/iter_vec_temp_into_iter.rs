// kind = "pass"
// stdout = "6 9 [1, 3, 5, 7] 987\n"
// exit = 0
//
// `into_iter()` by value on a vector written in place rather than bound to a name:
// the literal's vector, and the vector a chain above it gathered. A by-value
// `into_iter` hands the loop a buffer, and the lowering took one only from a name
// it could empty — so every one of these was refused by name while the same calls
// on a binding compiled. The temporary is promoted to a local of the chain's own
// and the loop takes its buffer, which is what `for x in v` already does for `v`.
// The `rev` pair is the materialising adapter: it builds a vector, and the
// `into_iter` above it reads that one the same way.
// ---
fn main() {
    let by_sum: u8 = vec![1u8, 2, 3].into_iter().sum();
    let mut by_loop = 0u8;
    for x in vec![4u8, 5].into_iter() {
        by_loop += x;
    }
    let gathered: Vec<u8> = (0u8..4).map(|x| x * 2).collect::<Vec<u8>>().into_iter().map(|x| x + 1).collect();
    let mut backwards = 0u16;
    for x in vec![7u16, 8, 9].into_iter().rev() {
        backwards = backwards * 10 + x;
    }
    println!("{} {} {:?} {}", by_sum, by_loop, gathered, backwards);
}
