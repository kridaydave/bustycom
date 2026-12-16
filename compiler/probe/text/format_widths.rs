// Formatting widths, alignment, zero padding and precision in `format!`.
fn main() {
    println!("[{:>6}] [{:<6}] [{:^6}]", 42, 42, 42);
    println!("[{:08}] [{:08}]", 42, -42);
    println!("[{:.3}] [{:.1}] [{:8.3}]", 3.14159, 2.05, 1.5);
    println!("[{:b}] [{:x}] [{:o}] [{:X}]", 10, 255, 8, 255);
    println!("[{:+.2}] [{:e}]", 2.5, 1234.5);
    let padded = format!("{:>5}|", "ab");
    println!("{} {}", padded.len(), padded);
}
