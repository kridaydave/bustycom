// kind = "pass"
// stdout = "[\"a!\"]\n[\"ab!\"]\n[[1, 9], [2, 3, 9]]\n[13]\n[\"keep\"]\n[\"aa\"]\n"
// exit = 0
//
// `retain_mut`'s closure parameter is the `&mut T` rustc's is. The walk passes
// the element as a reference the method surface reads through, so
// `v.retain_mut(|s| { s.push('!'); true })` over a `Vec<String>` writes the
// element in place and prints `["a!"]`, where this build refused its own `&mut s`
// with `E0596` ("cannot borrow `s` as mutable, as it is not declared as mutable").
//
// The defect was the parameter's spelling rather than the borrow checker: the hint
// the walk handed the closure was `Ty::PrimRef` for every element that is not a
// struct, while a written `&mut String`, a `for` loop's `iter_mut()` binding and
// every other parameter a program can write through are the `Ty::RefTo`
// `iter::reference_to` names. A scalar element keeps `PrimRef`, so the
// `*x += 10` line is the shape that must not move.
//
// The shared half is the same walk one borrow weaker: `retain`'s `&T` reads the
// element and cannot write it, which is the refusal `retain_shared_write` pins.
// ---
fn main() {
    let mut v = vec![String::from("a")];
    v.retain_mut(|s| { s.push('!'); true });
    println!("{:?}", v);

    let mut kept = vec![String::from("ab"), String::from("c")];
    kept.retain_mut(|s| { s.push('!'); s.len() > 2 });
    println!("{:?}", kept);

    let mut nested: Vec<Vec<i64>> = vec![vec![1], vec![2, 3]];
    nested.retain_mut(|n| { n.push(9); n.len() < 4 });
    println!("{:?}", nested);

    let mut numbers = vec![1i64, 2, 3];
    numbers.retain_mut(|x| { *x += 10; *x > 12 });
    println!("{:?}", numbers);

    let mut shared = vec![String::from("keep"), String::from("go")];
    shared.retain(|s| s.len() > 3);
    println!("{:?}", shared);

    let mut text: Vec<&str> = vec!["aa", "b"];
    text.retain_mut(|s| s.len() > 1);
    println!("{:?}", text);
}
