// kind = "pass"
// stdout = "0 0 0\n0 9 0\n524288\n0\n0\n"
// exit = 0
// ---
// A 524288-element byte repeat — a 512 kB buffer, the shape a real program writes
// as `[0u8; 524288]`. It compiles because a repeat is one value and a length that
// codegen fills in a loop, not a list `llc` lays out one node per element; the
// elements read back zero at both ends and in the middle, a write to the middle
// leaves its neighbours alone, and the sum of every element is the zero it was
// filled with, so the fill covered the whole array and nothing past it.
fn main() {
    let a = [0u8; 524288];
    println!("{} {} {}", a[0], a[262144], a[524287]);
    let mut b = [0u8; 524288];
    b[262144] = 9;
    println!("{} {} {}", b[0], b[262144], b[524287]);
    println!("{}", a.len());
    let mut sum: u64 = 0;
    let mut i = 0;
    while i < 524288 {
        sum = sum + a[i] as u64;
        i = i + 1;
    }
    println!("{}", sum);
    println!("{}", b[524287]);
}
