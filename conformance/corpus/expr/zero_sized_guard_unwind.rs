// kind = "pass"
// stdout = "inner body\nguard ran\ntagged ran\n"
// exit = 101
//
// The path a guard matters most on. An unwind record is built from the frame's
// locals and the filter dropped every zero-sized one — a value with no storage has
// no slot to name — so no zero-sized guard ran while a panic walked the frames.
//
// The record's entry for a zero-sized local now names rustc's dangling address
// instead of a slot that does not exist, and both frames' guards run, innermost
// first: `inner`'s then `outer`'s. `stdout` is the observable part; the panic
// message goes to stderr with a process id rustc and this build both print, and the
// exit status is 101 in both.
// ---
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        println!("guard ran");
    }
}

struct Tagged;

impl Drop for Tagged {
    fn drop(&mut self) {
        println!("tagged ran");
    }
}

fn inner() {
    let _g = Guard;
    println!("inner body");
    panic!("boom");
}

fn outer() {
    let _t = Tagged;
    inner();
}

fn main() {
    outer();
}
