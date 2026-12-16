//! The assert family and `matches!`: the macros a crate's prelude supplies.
//!
//! Each is a check that either passes or ends the program with rustc's panic
//! status, and the last check in `main` is a failing one — so the comparison this
//! file takes part in covers the passing checks, the values they print, and the
//! exit status 101 both compilers end at.

fn classify(n: u8) -> u8 {
    if matches!(n, 3) {
        1
    } else {
        0
    }
}

fn main() {
    assert!(true);
    assert!(1 < 2);
    assert!(1 < 2, "one is less than two");
    assert_eq!(2 + 2, 4);
    assert_ne!(2 + 2, 5);
    debug_assert!(true);
    debug_assert_eq!(3 * 3, 9);
    debug_assert_ne!(3 * 3, 10);
    assert!(classify(3) == 1);
    assert!(classify(2) == 0);
    println!("{}", classify(3));
    // A bounds check and an assert in one function: both reach for `@stderr` and
    // `exit`, and a module that declared either twice would be an object the IR
    // assembler refuses.
    let values = [1, 2, 3];
    assert_eq!(values[1], 2);
    println!("{}", matches!(0, 0));
    println!("{}", matches!(7, 1));
    // A message that carries placeholders is a format string with arguments, and
    // each of these checks holds: the text is the one rustc would have written had
    // the check failed.
    let lanes = 32usize;
    debug_assert!(lanes >= 32, "vector needs {} lanes, had {}", lanes, 33usize);
    debug_assert_eq!(lanes, 32, "lanes {:?} and {}", lanes, "none");
    assert!(lanes >= 32, "assert formats too: {}", lanes);
    assert_eq!(1 + 1, 3);
    println!("not reached");
}
