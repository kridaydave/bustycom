// kind = "error"
// code = "E0200"
//
// A dependency's `pub unsafe trait` is an unsafe trait in the dependent. The
// `trait` record carried no safety, so the reader registered every imported
// declaration as a safe trait and the `impl` check — which asked only whether the
// row was an *auto* trait — let a plain `impl helper::Blob for S` through: rustc's
// `E0200` compiled here and ran.
//
// The promise is not the declaring crate's own: bytemuck's `Pod` and zerocopy's
// `FromBytes` are the shapes whose whole contract is this keyword, so the bit has
// to cross the image the way `unsafe fn`'s already does.
// ---
struct S;

impl helper::Blob for S {
    fn bytes(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", helper::Blob::bytes(&S));
}
