// kind = "pass"
// stdout = "yes\n1 true true\n5 true\n"
// exit = 0
//
// `&&place` at the start of an expression is two borrows, not the `&&` operator:
// rustc's parser splits the token in prefix position, so `&&b` is `&(&b)` and
// `&&mut x` is `&(&mut x)`. The zero-`syn` body parser read the joint pair as no
// expression at all — "expected an expression, found `&&`" — and the `syn` front
// end that answered after it parsed the program, so the shape was refused only
// where the fast parser is the only one consulted (`fmt/a_double_borrow_as_a_format_argument.rs`
// is that half, and it is one cause: the same token, unsplit).
//
// Two questions, because a double borrow asks both: can the pair be built at all
// (`let c = &&b`, and a third layer, `&&&n`), and does a comparison of two of them
// answer — `&&b == &&true` is rustc's blanket
// `impl<A: ?Sized, B: ?Sized> PartialEq<&B> for &A where A: PartialEq<B>` asked
// twice, and only its bottom layer is an instruction. Without the second question
// the pair was `E0277`, on a program rustc prints `yes` from.
// ---
fn main() {
    let a = 1i32;
    let b = true;
    let c = &&b;
    if &&b == &&true {
        println!("yes");
    }
    println!("{} {} {}", a, c, **c);
    let n = 5i32;
    let three = &&&n;
    println!("{} {}", ***three, &&n < &&7);
}
