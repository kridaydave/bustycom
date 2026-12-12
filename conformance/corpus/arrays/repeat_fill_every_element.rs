// kind = "pass"
// stdout = "7 30\n2 7\n"
// exit = 0
// ---
// A small repeat beside the large ones: every element holds the repeated value,
// the last element is the last index and not one past it, and writing one element
// changes one element. The large cases prove the length; this one proves the fill
// is contiguous, which a size-only check cannot see.
fn main() {
    let mut a = [7u8; 5];
    a[3] = 2;
    let mut sum = 0u32;
    for i in 0..5usize {
        sum = sum + a[i] as u32;
    }
    println!("{} {}", a[0], sum);
    println!("{} {}", a[3], a[4]);
}
