// kind = "pass"
// stdout = "7 8 10\n"
// exit = 0
//
// A temporary in a `for` head that is not a literal: a call's answer, a borrow
// written around one, and `iter_mut`. rustc keeps each of them until the loop ends.
// This build refused the first two by name ("a chain over a temporary sequence") and
// the third with E0596 about a binding nobody wrote, because the chain materialised
// the sequence in a block of its own and the loop then read it after it ended. All
// three are the site `for_head_temporary_u8` shows as a freed-heap read: a head that
// builds a temporary now binds it in front of the loop, exactly as the `iter()` arm
// already did for a vector written in place.
// ---
fn make() -> Vec<u8> {
    vec![7u8]
}

fn main() {
    let mut from_call = 0u8;
    for x in make().iter() {
        from_call += *x;
    }
    let mut from_borrow = 0u8;
    for x in &vec![8u8] {
        from_borrow += *x;
    }
    let mut written = 0u8;
    for x in vec![9u8].iter_mut() {
        *x += 1;
        written = *x;
    }
    println!("{} {} {}", from_call, from_borrow, written);
}
