// kind = "error"
// code = "E0201"
//
// One constant declared twice in one impl block.
// ---
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: usize = 1;
    const M: usize = 2;
}

fn main() {
    println!("{}", 1);
}
