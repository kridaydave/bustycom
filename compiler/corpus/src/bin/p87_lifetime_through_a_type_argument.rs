// A returned reference whose lifetime elides from a parameter's **type argument**:
// `struct R<'a, T>(&'a T); fn f(r: R<u32>) -> &u32 { r.0 }` is legal rustc, because
// `R<u32>` elides `R`'s own lifetime with the caller's, and that is the one input
// lifetime the output takes. The body reads a field *through the parameter*, so the
// value printed is the caller's — a build that refused the signature cannot print
// it, and a build that accepted the signature without making the parameter a lendable
// place answers the wrong number.
struct R<'a, T>(&'a T);

fn f(r: R<u32>) -> &u32 {
    r.0
}

fn main() {
    let x = 41u32;
    println!("{}", *f(R(&x)));
}
