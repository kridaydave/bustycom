// kind = "pass"
// stdout = "100 200\n1 1\n102 202\n32 64\n7 7\n103 204\n4294967295\n"
// exit = 0
//
// A call whose first segment is a **type parameter** and whose second is an
// associated type of that parameter's bound: `Float::SigType::from(0)` inside
// `fn write<Float: FloatTraits>`, which is `zmij`'s `src/lib.rs:1539` and the last
// wall in front of that crate. rustc resolves the qualifier in the type namespace —
// the projection the bound binds — and this build walked `Float` as a module and
// answered `E0433 could not find `Float` in `the crate root``, a name the program
// plainly declares.
//
// The wall only exists where a generic body is *checked*, which this build does
// once per instantiation: every function here is called at `f32` and at `f64`, so
// the shapes are read rather than laid aside.
//
// `from` is the interesting half. `SigType: UInt` and `UInt: From<u8>` are what
// name the argument's type — the only sources the bound promises are `u8` and
// `bool`, and an integer literal fits one of them — so `SigType::from(0)` is the
// `u32`/`u64` conversion core writes, which this build lowers as the cast its
// own `u32::from(u8)` table makes. The rest is the shapes that must keep working
// beside it: the method the bound declares on the associated type (`wide`), the
// associated constant reached through the parameter (`Float::BITS`), the associated
// function the *trait* declares returning `Self::SigType` (`Float::named()`), the
// qualified spelling of the same type in a signature (`<Float as FloatTraits>::
// SigType`), and a concrete type's own associated constant (`u32::MAX`).
// ---
trait UInt: From<u8> {
    fn wide(self) -> u64;
}

impl UInt for u32 {
    fn wide(self) -> u64 {
        self as u64 + 100
    }
}

impl UInt for u64 {
    fn wide(self) -> u64 {
        self + 200
    }
}

trait FloatTraits {
    type SigType: UInt;
    const BITS: i32;
    fn to_bits(self) -> Self::SigType;
    fn named() -> Self::SigType {
        Self::SigType::from(7)
    }
}

impl FloatTraits for f32 {
    type SigType = u32;
    const BITS: i32 = 32;
    fn to_bits(self) -> u32 {
        self.to_bits()
    }
}

impl FloatTraits for f64 {
    type SigType = u64;
    const BITS: i32 = 64;
    fn to_bits(self) -> u64 {
        self.to_bits()
    }
}

fn zero<Float: FloatTraits>() -> u64 {
    Float::SigType::from(0).wide()
}

fn one<Float: FloatTraits>() -> Float::SigType {
    Float::SigType::from(1)
}

fn widened<Float: FloatTraits>() -> u64 {
    Float::SigType::from(2).wide()
}

fn named<Float: FloatTraits>() -> Float::SigType {
    Float::named()
}

fn bits<Float: FloatTraits>(value: Float) -> i32 {
    value.to_bits();
    Float::BITS
}

fn qualified<Float: FloatTraits>(bits: <Float as FloatTraits>::SigType) -> u64 {
    bits.wide()
}

fn main() {
    println!("{} {}", zero::<f32>(), zero::<f64>());
    println!("{} {}", one::<f32>(), one::<f64>());
    println!("{} {}", widened::<f32>(), widened::<f64>());
    println!("{} {}", bits(1.0f32), bits(1.0f64));
    println!("{} {}", named::<f32>(), named::<f64>());
    println!("{} {}", qualified::<f32>(3), qualified::<f64>(4));
    println!("{}", u32::MAX);
}
