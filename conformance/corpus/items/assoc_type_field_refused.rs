// kind = "refuse"
// stdout = "7 3\n"
// exit = 0
// code = "BUSTY002"
//
// A field whose type is an associated type of a *parameter*: `Holder<u8>` is eight
// bytes and `Holder<u32>` is one, so the field type moves into the instantiation
// and no single layout answers for the template. rustc accepts the declaration and
// runs it; this build refuses it by name, before any read of the field, which is
// the honest half of a wall the layout cannot yet express.
//
// `zmij` writes the same shape at `src/lib.rs:1132` — `struct DecDigits<Float:
// FloatTraits> { digits: Float::DecDigitsType, … }` — with two instantiations,
// `f32` and `f64`. The fix is a per-instantiation `AdtLayout` computed in resolve
// by substituting the template's field types through `subst_shape` (which already
// normalises a projection) and lifting the refusal in `fields_of` last. When that
// lands this case compiles, and the rig will demand it be promoted to `pass` in
// the same commit — a tripwire, not a promise.
// ---
trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

impl Sealed for u32 {
    type Buffer = u8;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

fn main() {
    let wide: Holder<u8> = Holder { b: 7u64 };
    let narrow: Holder<u32> = Holder { b: 3u8 };
    println!("{} {}", wide.b, narrow.b);
}
