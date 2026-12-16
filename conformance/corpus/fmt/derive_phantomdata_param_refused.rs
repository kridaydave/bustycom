// kind = "pass"
// stdout = "P(PhantomData<u8>) P(PhantomData<u64>)\n"
// exit = 0
//
// A `PhantomData` argument that is a type parameter: rustc's `type_name::<T>()`
// answers the name of the type the parameter is instantiated with. One
// declaration, two instantiations, two texts — `PhantomData<u8>` and
// `PhantomData<u64>` — so no phase that reads the declaration holds either, and
// the derive asks `core::any::type_name` at the call site instead.
//
// This is the shape clap_builder's four `#[derive(Debug)]` walls have
// (`EnumValueParser<E>`, `RangedI64ValueParser<T>`, `RangedU64ValueParser<T>`,
// `_infer_ValueParser_for<T>`), which is why resolution could not have named them
// and the fix is a `type_name` rather than a plumbed path.
//
// The file keeps its old name: a rename would read to the gate as a deletion of a
// case the record still counts.
// ---
use core::marker::PhantomData;

#[derive(Debug)]
struct P<T>(PhantomData<T>);

fn main() {
    let a: P<u8> = P(PhantomData);
    let b: P<u64> = P(PhantomData);
    println!("{:?} {:?}", a, b);
}
