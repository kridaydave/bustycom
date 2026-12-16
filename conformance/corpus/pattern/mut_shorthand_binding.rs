// kind = "pass"
// stdout = "13 3 10 6 1\n"
// exit = 0
// ---
// A struct pattern's shorthand field takes the binding mode in front of the
// field's own name: `Pair { mut left }` binds `left` mutably and
// `Pair { ref left }` binds a reference to it, exactly as the long spelling
// `Pair { left: mut bound }` does behind the colon. The mode belongs to the
// shorthand, so it is read before the name — which is also why rustc refuses
// `Pair { ref mut left: other }` and asks for the modifier after the colon
// rather than reading the written one as a prefix of the member.
//
// `ref mut` on a shorthand field is the same mutable borrow of the matched place,
// and `ref_mut_shorthand_refused` in this category is that reading on its own —
// the file keeps its name from the build that refused it.
struct Pair {
    left: i32,
    right: i32,
}

fn main() {
    let pair = Pair { left: 1, right: 2 };

    let doubled = match pair {
        Pair { mut left, right } => {
            left += 10;
            left + right
        }
    };

    let referred = match pair {
        Pair { ref left, right } => *left + right,
    };

    let (let_left, let_right) = {
        let Pair { mut left, right } = Pair { left: 5, right: 6 };
        left *= 2;
        (left, right)
    };
    let borrowed = {
        let Pair { ref left, .. } = pair;
        *left
    };

    println!("{} {} {} {} {}", doubled, referred, let_left, let_right, borrowed);
}
