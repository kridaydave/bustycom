// kind = "pass"
// stdout = "0\n1\nok\n"
// exit = 0
//
// A field of a variantless enum is a marker, not a tagged value. `enum Void {}`
// has no variant at all, so `layout_from_adt` gives it neither a tag nor a member
// and rustc sizes it 0 — serde's `Impossible<Ok>` is this shape exactly, and a
// field of it was refused as "a field of the zero-sized type `Void`" until a
// variantless enum counted as placeable. The second width is the same field with
// a byte beside it, so a layout that gave `Void` a slot would disagree here.
// ---
use core::marker::PhantomData;
use core::mem::size_of;

enum Void {}

struct Impossible<Ok> {
    void: Void,
    ok: PhantomData<Ok>,
}

impl<Ok> Impossible<Ok> {
    fn never(&mut self) -> Ok {
        match self.void {}
    }
}

struct Beside {
    void: Void,
    n: u8,
}

fn main() {
    println!("{}", size_of::<Impossible<u8>>());
    println!("{}", size_of::<Beside>());
    println!("ok");
}
