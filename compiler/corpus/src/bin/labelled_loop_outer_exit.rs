// `break 'a` leaves the loop the label names, not the innermost one. A build
// that folded the label away would exit the inner loop instead, run the outer
// loop to completion and print a different count — a wrong program that still
// compiles, which is what this case is here to catch.
pub fn main() {
    // `break 'outer` from inside a `while` ends the `for` around it.
    let mut runs = 0u32;
    let mut total = 0u32;
    'outer: for i in 0..5 {
        runs += 1;
        let mut j = 0;
        while j < 5 {
            j += 1;
            if j == 2 && i == 1 {
                break 'outer;
            }
            // `continue 'outer` skips the `+= 100` below, which only a jump to the
            // outer loop's own step can do.
            if j == 2 {
                total += 1;
                continue 'outer;
            }
            total += 10;
        }
        total += 100;
    }
    println!("runs {} total {}", runs, total);

    // The same two jumps on a labelled `while`, from inside its own `for`.
    let mut w = 0;
    let mut seen = 0;
    'wind: while w < 4 {
        w += 1;
        for k in 0..4 {
            seen += 1;
            if k == 1 && w == 2 {
                continue 'wind;
            }
            if k == 2 && w == 3 {
                break 'wind;
            }
        }
    }
    println!("w {} seen {}", w, seen);

    // An unlabelled `break` still leaves the innermost loop.
    let mut outer = 0;
    let mut inner_turns = 0;
    for _ in 0..3 {
        outer += 1;
        let mut k = 0;
        while k < 4 {
            k += 1;
            inner_turns += 1;
            if k == 2 {
                break;
            }
        }
    }
    println!("outer {} inner {}", outer, inner_turns);
}
