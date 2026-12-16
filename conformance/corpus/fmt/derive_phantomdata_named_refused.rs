// kind = "pass"
// stdout = "Named { data: PhantomData<core::option::Option<u8>>, tag: 1 }\n"
// exit = 0
//
// A `PhantomData` argument that is a *named* type: rustc's `type_name` spells the
// whole path (`core::option::Option<u8>`), so a build that wrote
// `PhantomData<Option<u8>>` would emit output rustc never writes. The derive now
// asks `core::any::type_name` for the argument instead of spelling it from the
// source, and the path is the one resolution gave the def — the same fact that
// used to make this file a refusal.
//
// The file keeps its old name: a rename would read as a deletion of a case the
// record still counts. `derive_phantomdata_debug` holds the shapes the source
// spells itself, and `derive_phantomdata_param` the argument that is a parameter.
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
