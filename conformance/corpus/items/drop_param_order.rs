// kind = "pass"
// stdout = "in one two\ndrop local\ndrop two\ndrop one\nback\n"
// exit = 0
//
// A callee releases what its frame owns before its caller resumes, and inside the
// frame the parameters go in the reverse of the order they were written — after
// the body's own locals, which are newer. The names are the witness: a build that
// released parameters in declaration order prints `drop one` before `drop two`,
// and one that left them to the caller prints both after `back`.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn both(first: D, second: D) {
    let local = D("local");
    println!("in {} {}", first.0, second.0);
}

fn main() {
    both(D("one"), D("two"));
    println!("back");
}
