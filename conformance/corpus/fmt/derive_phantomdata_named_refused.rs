// kind = "refuse"
// code = "BUSTY002"
// stdout = "Named { data: PhantomData<core::option::Option<u8>>, tag: 1 }\n"
// exit = 0
//
// The one shape the `PhantomData` leaf cannot write: rustc's `type_name` spells a
// named type's whole path (`core::option::Option<u8>`, `my_crate::Foo`), and only
// resolution knows that path, so a build that printed `PhantomData<Option<u8>>`
// would emit output rustc never writes. The refusal names the reason; the
// scalar, reference, slice, tuple and pointer shapes are the ones the source
// spells itself, and `derive_phantomdata_debug` holds them.
// ---
use core::marker::PhantomData;

#[derive(Debug)]
struct Named {
    data: PhantomData<core::option::Option<u8>>,
    tag: u8,
}

fn main() {
    let n = Named { data: PhantomData, tag: 1 };
    println!("{:?}", n);
}
