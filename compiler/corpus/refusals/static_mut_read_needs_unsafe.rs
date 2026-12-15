// A read of a `static mut` is the use an `unsafe` block exists to permit, exactly as
// a write is. The case used to write and never read, which is the direction that
// worked: a read outside `unsafe` compiled and printed the value.
static mut N: i64 = 0;

fn main() {
    println!("{}", N);
}
