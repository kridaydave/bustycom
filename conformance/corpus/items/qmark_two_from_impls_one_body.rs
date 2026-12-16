// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// Two `?` in one body whose errors convert into one user enum through two `From`
// impls that share a self type and differ only in the trait's argument. rustc
// picks the impl whose argument is the operand's error type, so this prints `3`.
//
// The lookup that answered the conversion used to key on the self type alone: the
// first `from` row of the enum was taken for both, so the second `?` reported
// `expected A, found B` (E0308) and the missing conversion (E0277) on a program
// rustc compiles. The block is what tells two impls' methods apart.
// ---
struct Int;
struct Float;

enum E {
    A(Int),
    B(Float),
}

impl From<Int> for E {
    fn from(_e: Int) -> E {
        E::A(Int)
    }
}

impl From<Float> for E {
    fn from(_e: Float) -> E {
        E::B(Float)
    }
}

fn int() -> Result<i32, Int> {
    Ok(1)
}

fn float() -> Result<i32, Float> {
    Ok(2)
}

fn total() -> Result<(), E> {
    let a = int()?;
    let b = float()?;
    println!("{}", a + b);
    Ok(())
}

fn main() {
    let _ = total();
}
