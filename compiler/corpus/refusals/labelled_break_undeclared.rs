// A label names a loop to break out of. One no enclosing loop carries is a
// refusal, never a jump to the innermost loop: that would leave a loop the
// program did not name and still compile. rustc's own code is E0426.
fn main() {
    loop {
        break 'missing;
    }
}
