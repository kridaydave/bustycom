// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make. `#[diagnostic::frobnicate]` is a member of the
// `diagnostic` namespace that rustc does not have: it warns "unknown diagnostic
// attribute" and compiles the program, which prints `2`. This build refuses it by
// name instead, because a namespace member it has never heard of is an attribute
// nobody classified, and accepting one silently would be the wrong acceptance this
// compiler does not do. The two shapes are deliberately split: the one member this
// build reads is `diagnostic::on_unimplemented`
// (`corpus/items/diagnostic_on_unimplemented.rs`), and everything else in the
// namespace is named here rather than dropped.
//
// This row pins the shape rather than discriminating a branch: master refuses it
// too, as "an attribute this build has not classified". What the row holds is that
// the namespace stays refused by name once one member of it is read, and that the
// refusal is `BUSTY002` rather than an accepted attribute.
// ---
#[diagnostic::frobnicate]
pub trait Marker {
    fn mark(&self) -> u8;
}

pub struct S;

impl Marker for S {
    fn mark(&self) -> u8 {
        2
    }
}

fn main() {
    println!("{}", S.mark());
}
