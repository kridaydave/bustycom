// kind = "pass"
// stdout = "578437695752307201\n"
// exit = 0
//
// ---
// `slice.try_into().unwrap()` to an owned `[u8; 8]` through a type alias, fed
// to the alias's associated byte-order conversion `Chunk::from_le_bytes`.
type Chunk = u64;
fn from_slice(bytes: &[u8]) -> u64 {
    Chunk::from_le_bytes(bytes.try_into().unwrap())
}
fn main() {
    let b = [1u8, 2, 3, 4, 5, 6, 7, 8];
    println!("{}", from_slice(&b));
}
