// kind = "pass"
// stdout = "runs 2 total 21\nw 3 seen 9\nouter 3 inner 6\n"
// exit = 0
//
// `break 'outer` and `continue 'outer` reach the loop the label names, not the
// innermost one. Every count here moves if the label is folded away: the `for`
// would run five turns instead of two, the `continue 'wind` would only skip the
// inner `for`'s last element, and the unlabelled `break` at the end would leave
// the `for` instead of the `while`.
// ---
fn main() {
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
            if j == 2 {
                total += 1;
                continue 'outer;
            }
            total += 10;
        }
        total += 100;
    }
    println!("runs {} total {}", runs, total);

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
