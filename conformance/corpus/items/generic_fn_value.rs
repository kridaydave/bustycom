// kind = "pass"
// stdout = "21\n7\n<9>\n[1, 2, 3]\n42\n"
// exit = 0
// ---
// A generic function read as a value, where the position names the
// instantiation. One address is one instantiation's, so the expected type is what
// settles the parameters: an annotated `fn(..)` binding, a parameter written as a
// function pointer, a `map` whose step argument asks for `FnMut(Item) -> B`, and
// the qualified spelling of the same function. rustc infers every one of them
// from the expected type, and this build reads the same signature from the same
// place.
//
// The position that names nothing is its own case: `let f = generic_fn;` is
// rustc's E0282 here, because this build settles a use at the expression that
// reads it rather than at a later call.
fn twice<T: Copy>(x: T) -> T {
    x
}

fn show<T: std::fmt::Display>(x: T) -> String {
    format!("<{}>", x)
}

fn apply(f: fn(i64) -> i64, n: i64) -> i64 {
    f(n)
}

mod m {
    pub fn bump<T: std::ops::Add<Output = T> + From<u8>>(x: T) -> T {
        x + T::from(1u8)
    }
}

fn main() {
    let f: fn(i64) -> i64 = twice;
    println!("{}", f(21));
    println!("{}", apply(twice, 7));
    let name: fn(u32) -> String = show;
    println!("{}", name(9));
    let v: Vec<u32> = vec![1, 2, 3];
    let w: Vec<u32> = v.iter().copied().map(twice).collect();
    println!("{:?}", w);
    let g: fn(u16) -> u16 = m::bump;
    println!("{}", g(41));
}
