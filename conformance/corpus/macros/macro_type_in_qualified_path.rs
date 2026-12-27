// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A type macro inside a qualified path's self type: `<Tok![,]>::default()` where
// `Tok![,]` expands to a struct. syn writes `<Token![,]>::default()` in its
// printing code.
// ---
pub struct Comma;

impl Default for Comma {
    fn default() -> Self {
        Comma
    }
}

macro_rules! Tok {
    [,] => { Comma };
}

fn main() {
    let _ = <Tok![,]>::default();
    println!("ok");
}
