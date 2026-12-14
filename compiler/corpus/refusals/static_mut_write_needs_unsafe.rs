static mut COUNTER: u8 = 0;

fn main() {
    COUNTER = 1;
    println!("{}", COUNTER);
}
