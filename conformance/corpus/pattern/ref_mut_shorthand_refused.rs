// kind = "pass"
// stdout = "103 101\n"
// exit = 0
//
// TLDR: the shorthand `ref mut` field asks for a *mutable* borrow of the matched
// place, and the write through it reaches the struct: `*left += 100` leaves
// `pair.left` at 101, so the arm answers `103` and the next line prints `101`.
//
// The file keeps the name from the build that refused this: it was `BUSTY002`,
// "a `ref mut` binding (a mutable borrow of a matched place)", refused by name
// wherever the pattern wrote it because the `ref` binding this build could make
// was a shared one with nothing that wrote back through it. The borrow lowering
// made the refusal unnecessary rather than moving the program.
//
// The spelling is still the point this case was written for: the shorthand reads
// its mode in front of the field's own name, so a front end that could not parse
// the shorthand would never reach the checker and the program would stop for a
// reason about syntax instead of about the borrow it asks for. `pair.left` after
// the match is what separates this from the copy it used to be.
// ---
struct Pair {
    left: i32,
    right: i32,
}

fn main() {
    let mut pair = Pair { left: 1, right: 2 };
    let bumped = match pair {
        Pair { ref mut left, right } => {
            *left += 100;
            *left + right
        }
    };
    println!("{} {}", bumped, pair.left);
}
