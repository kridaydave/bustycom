// A `char` at a placeholder's flags — a width with a fill and an alignment, and a
// precision that truncates the scalar — which was the refusal `refusals/char_width.rs`
// until the scalar's UTF-8 reached the string leaf rustc's own `Display for char`
// pads through.
fn main() {
    println!("[{:>5}] [{:<5}] [{:^5}] [{:*^5}]", 'a', 'a', 'a', 'a');
    println!("[{:.0}] [{:.1}] [{:>5}] [{:^4}]", 'a', 'a', 'é', '日');
}
