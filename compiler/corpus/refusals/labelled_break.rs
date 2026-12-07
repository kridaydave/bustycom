// A labelled `break` names a loop by label. Dropping the label would retarget it
// at the innermost loop, so a labelled loop is refused by name.
fn main() {
    'outer: loop {
        loop {
            break 'outer;
        }
        println!("never");
    }
    println!("after");
}
