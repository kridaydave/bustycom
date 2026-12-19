// kind = "pass"
// stdout = "16 8\n8 8\n8 8\n"
// exit = 0
//
// The same three answers through a type alias: `Object` is `&dyn Debug`, and the
// alias changes nothing about how wide a reference to it is.
//
// This is the path that reaches the layout from a name rather than from a written
// `&`, and on master it answered twice over: `ObjectRef` (an alias for `&&dyn
// Debug`) printed 16, and `SliceRef` (an alias for `&&[u8]`) was **refused** as a
// type with no size — the inner `&&[u8]` had been read as the slice itself, so an
// alias for a two-word value looked unsized. rustc runs both and prints 8.
// ---
type Object = &'static (dyn Debug + 'static);
type ObjectRef = &'static &'static (dyn Debug + 'static);
type SliceRef = &'static &'static [u8];

use std::fmt::Debug;
use std::mem::{align_of, size_of};

fn main() {
    println!("{} {}", size_of::<Object>(), align_of::<Object>());
    println!("{} {}", size_of::<ObjectRef>(), align_of::<ObjectRef>());
    println!("{} {}", size_of::<SliceRef>(), align_of::<SliceRef>());
}
