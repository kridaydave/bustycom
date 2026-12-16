// The formatting a log line uses: widths, integer bases, and a composite debug.
fn main() {
    println!("{:>5}|{:<5}|{:^5}", 1, 2, 3);
    println!("{:05}", 42);
    println!("{:x} {:X} {:o} {:b}", 255, 255, 8, 5);
    println!("{:?}", vec![1, 2]);
    println!("{} {:?} {}", "s", 'c', true);
    println!("{} {} {}", 3.5, -2, 1e3);
}
