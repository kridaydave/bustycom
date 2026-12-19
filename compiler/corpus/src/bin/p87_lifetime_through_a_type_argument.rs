// A returned reference whose lifetime elides from a parameter's **type argument**:
// `struct R<'a, T>(&'a T); fn f(r: R<u32>) -> &u32` is legal rustc, because `R<u32>`
// elides `R`'s own lifetime and that is the one input lifetime the output takes. The
// E0106 rule refused it while it counted only a written `&` and a receiver, and that
// over-refusal is what stopped `anyhow`'s `error.rs` from compiling — a rule wide
// enough to catch `fn empty() -> &[u8]` (no input lifetime anywhere) must not catch
// this. `f` diverges, so it is declared and never called; the print below is the
// running half.
struct R<'a, T>(&'a T);

fn f(r: R<u32>) -> &u32 {
    loop {}
}

fn main() {
    let x = 7u32;
    let r = R(&x);
    println!("{}", *r.0);
}
