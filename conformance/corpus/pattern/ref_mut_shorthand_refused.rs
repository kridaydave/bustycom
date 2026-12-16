// kind = "refuse"
// code = "BUSTY002"
// stdout = "103 101\n"
// exit = 0
// ---
// The shorthand `ref mut` field asks for the same thing the long spelling
// `Pair { left: ref mut bound }` does — a *mutable* borrow of the matched place
// — and this build refuses that borrow by name wherever the pattern writes it,
// because the `ref` binding it can make is a shared one with nothing that writes
// back through it. The spelling is the only difference here: the shorthand reads
// its mode in front of the field's own name, and the field's name is what the
// program binds, so the arm below is `items/ref_payload_mut_refused`'s refusal in
// the shorthand form.
//
// Taking the refusal at the shorthand rather than at the long form is the point:
// a front end that could not parse the shorthand would never reach the checker,
// and the program would stop for a reason about syntax instead of about the
// borrow it asks for.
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
