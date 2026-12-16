// rustc promotes `&7` to a constant with an address, and this build now places a
// reference to a constant value in read-only data — `&["a", "b"]`, `&7`, `&P { .. }`
// are all the same mechanism, and `compiler/corpus/src/bin/p_static_reference_constant.rs`
// is what asserts it. What is still refused is the *other* reference: `&A` where `A`
// is a `static` asks for another global's address, which is a relocation this build
// does not emit, so a static holding one would point at nothing.
static A: i32 = 7;
static R: &i32 = &A;

fn main() {
    println!("{}", R);
}
