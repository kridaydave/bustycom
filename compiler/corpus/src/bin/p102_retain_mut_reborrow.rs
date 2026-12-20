// `retain_mut`'s closure parameter is the `&mut T` rustc's is, so the closure may
// write through it — `v.retain_mut(|s| { s.push('!'); true })` over a
// `Vec<String>` printed `["a!"]` under rustc and refused its own `&mut s` here
// (`E0596`, "cannot borrow `s` as mutable, as it is not declared as mutable").
//
// The cause was the parameter's *spelling*, not the borrow checker: the hint the
// walk handed the closure was `Ty::PrimRef` for every element that is not a
// struct, while a written `&mut String`, a `for` loop's `iter_mut()` binding and
// every other closure parameter that can be written through are the `Ty::RefTo`
// the method surface reads through (`iter::reference_to`). A scalar stays
// `PrimRef`, so `|x| *x += 10` is unchanged.
//
// One mechanism per line: the write rustc allows (`push` into a `String`), the
// same write deciding whether the element survives, a container element writing
// through its own `&mut Vec<T>`, the scalar shape beside it, `retain`'s shared
// parameter still reading the element, and a `&str` element borrowed rather than
// moved.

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
