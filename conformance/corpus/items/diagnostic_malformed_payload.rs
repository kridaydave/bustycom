// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make. This is the member this build does read
// (`diagnostic::on_unimplemented`) with a payload outside its grammar: `bogus` is
// not one of `message`, `label` and `note`. rustc warns "malformed
// `diagnostic::on_unimplemented` attribute" and compiles the program, which prints
// `2`; this build refuses it by name, because the payload is the text a failed
// bound would print and a key the attribute does not have is a message this build
// cannot read, not one it may skip. The malformed shapes are the same refusal: a
// non-string value, a second `message` or `label`, an empty payload, a `{…}` that
// names no parameter the trait has, and a positional or formatted placeholder.
//
// This row pins the shape rather than discriminating a branch: master refuses it
// too, as "an attribute this build has not classified", before a payload is read at
// all. What the row holds is that reading the member did not turn a payload this
// build cannot parse into an acceptance.
// ---
#[diagnostic::on_unimplemented(bogus = "a key this attribute does not have")]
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
