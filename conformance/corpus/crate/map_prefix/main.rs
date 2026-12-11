// kind = "pass"
// stdout = "42\n42\n"
// exit = 0
// ---
pub fn map_double(x: i64) -> i64 {
    x * 2
}
pub fn btree_double(x: i64) -> i64 {
    x * 3
}
fn main() {
    println!("{}", map_double(21));
    println!("{}", btree_double(14));
}
