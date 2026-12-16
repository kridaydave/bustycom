// kind = "refuse"
// code = "BUSTY002"
// stdout = "P(PhantomData<u8>) P(PhantomData<u64>)\n"
// exit = 0
//
// The other reason a `PhantomData` argument's text can be missing, and a
// different one from `derive_phantomdata_named_refused`: here the argument is a
// type parameter, and rustc's `type_name::<T>()` answers the name of the type the
// parameter is instantiated with. One declaration, two instantiations, two texts
// — `PhantomData<u8>` and `PhantomData<u64>` — so no phase that reads the
// declaration holds either. clap_builder's four `#[derive(Debug)]` walls are this
// shape (`EnumValueParser<E>`, `RangedI64ValueParser<T>`,
// `RangedU64ValueParser<T>`, `_infer_ValueParser_for<T>`), which is why
// resolution would not have named them and the fix is a `type_name` rather than a
// plumbed path.
// ---
use core::marker::PhantomData;

#[derive(Debug)]
struct P<T>(PhantomData<T>);

fn main() {
    let a: P<u8> = P(PhantomData);
    let b: P<u64> = P(PhantomData);
    println!("{:?} {:?}", a, b);
}
