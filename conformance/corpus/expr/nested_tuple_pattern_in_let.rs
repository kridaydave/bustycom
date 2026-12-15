// kind = "pass"
// stdout = "1 2 3\n4 5 6\n7 8 9 10\n11 12 13\n21 21 22\n"
// exit = 0
//
// A `let` whose pattern is a tuple whose element is itself a tuple pattern — the
// shape `let ((a, b), c)` over `t`, which #995 moved from a `BUSTY002` refusal
// into an accepted program. The element is read into its own local and the inner
// pattern is matched against it, at every depth: two levels either way round,
// three levels deep, a wildcard beside a binding, and a `mut` binding the
// statement then writes through. Every line is what rustc prints.
//
// The elements here are scalars. A nested element that owns a buffer —
// `((String, String), i32)` — is read out into a second owner and freed twice;
// that is an open defect of its own, and this row does not pin it.
// ---
fn main() {
    let t = ((1, 2), 3);
    let ((a, b), c) = t;
    println!("{} {} {}", a, b, c);
    let (x, (y, z)) = (4, (5, 6));
    println!("{} {} {}", x, y, z);
    let deep = (((7, 8), 9), 10);
    let (((p, q), r), s) = deep;
    println!("{} {} {} {}", p, q, r, s);
    let ((m, n), (o, _)) = ((11, 12), (13, 14));
    println!("{} {} {}", m, n, o);
    let ((mut u, v), w) = ((20, 21), 22);
    u += 1;
    println!("{} {} {}", u, v, w);
}
