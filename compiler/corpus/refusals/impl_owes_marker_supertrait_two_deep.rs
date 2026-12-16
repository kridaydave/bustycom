// The two-deep chain: `trait B: A` and `trait A: Copy`, so neither an `impl A for
// S` nor an `impl B for S` is legal for a type that is not `Copy` — rustc is E0277
// on both blocks. Each impl is asked about its own declaration's markers, which is
// what makes the depth irrelevant: `impl B` reaches `Copy` through `A` as an
// ordinary supertrait obligation, and `impl A` meets the marker itself.
trait A: Copy {}

trait B: A {}

struct S;

impl A for S {}

impl B for S {}

fn main() {}
