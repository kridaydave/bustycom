// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// The width a body leaves open is settled by the use site, not by the body: `|x| x *
// 2` only makes `x` *some* integer, and `call`'s `impl Fn(i64) -> i64` is what says
// which. rustc reads the closure's signature after the whole body has been checked,
// so the later `call(f)` still has a say; a build that fell back to `i32` at the
// closure would report a type mismatch here instead of printing `4`.
//
// The fallback still exists for a width nothing settles (`closure_param_from_body`'s
// arithmetic case is `i32` because nothing else names it) — it just happens at the
// end of the creating body, where the use sites are already behind it.
// ---
fn call(f: impl Fn(i64) -> i64) -> i64 {
    f(2)
}

fn main() {
    let doubled = |x| x * 2;
    println!("{}", call(doubled));
}
