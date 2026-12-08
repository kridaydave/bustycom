// A repeat longer than this build lays out: every local is a stack slot, so a
// million elements is already the frame. rustc accepts the length, which is why
// the bound is a named divergence and not a bug report.
fn main() {
    let a: [i64; 2000000] = [0; 2000000];
    println!("{}", a[0]);
}
