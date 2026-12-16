// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A `From` impl generic over its argument written *before* one that names its
// argument, both for the same enum, and a `?` from each. The generic header's
// parameter matches every type, so a lookup that reads the headers in declaration
// order matches it first for `Marker` too and its `Into<String>` bound then
// refuses a program rustc compiles. The impl that names the argument is the
// selection; the generic one is the fallback.
//
// The generic impl is written first deliberately: the reverse order passed before
// this unit, so only this order pins the choice.
// ---
struct Marker;

enum E {
    S(String),
    M(Marker),
}

impl<T: Into<String>> From<T> for E {
    fn from(t: T) -> E {
        E::S(t.into())
    }
}

impl From<Marker> for E {
    fn from(m: Marker) -> E {
        E::M(m)
    }
}

fn marked() -> Result<i32, Marker> {
    Ok(4)
}

fn text() -> Result<i32, String> {
    Ok(5)
}

fn total() -> Result<(), E> {
    let a = marked()?;
    let b = text()?;
    println!("{}", a + b);
    Ok(())
}

fn main() {
    let _ = total();
}
