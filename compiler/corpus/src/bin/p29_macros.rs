// `macro_rules!`: a definition inside a module used in that module, a recursive macro with a repetition and one arm per shape, an
// item-level macro that writes a function, a statement expansion that is several
// statements, `$x:pat`, `$x:ty`, `$x:literal`, `$x:ident` and `$x:tt`, a macro
// whose expansion calls another macro, and two arms told apart by a leading
// identifier.
macro_rules! sum {
    () => { 0 };
    ($head:expr) => { $head };
    ($head:expr, $($tail:expr),+) => { $head + sum!($($tail),+) };
}

macro_rules! constant {
    ($name:ident, $value:expr) => { fn $name() -> i64 { $value } };
}

macro_rules! bind_pair {
    ($($name:ident = $value:expr),* $(,)?) => { $(let $name = $value;)* };
}

macro_rules! classify {
    ($pattern:pat) => { match 2 { $pattern => 1, _ => 0 } };
}

macro_rules! typed {
    ($t:ty, $value:expr) => {{ let bound: $t = $value; bound }};
}

macro_rules! plus_one {
    ($value:literal) => { $value + 1 };
}

macro_rules! passthrough {
    ($($tokens:tt)+) => { $($tokens)+ };
}

macro_rules! double {
    ($x:expr) => { $x * 2 };
}

macro_rules! quadruple {
    ($x:expr) => { double!(double!($x)) };
}

macro_rules! dispatch {
    (square $x:expr) => { $x * $x };
    (negate $x:expr) => { 0 - $x };
}

constant!(seven, 7);
constant!(eleven, 11);

mod scale {
    macro_rules! doubled { ($x:expr) => { $x * 2 }; }

    pub fn eight() -> i64 {
        doubled!(4)
    }
}

fn main() {
    println!("{}", sum!(1, 2, 3, 4));
    println!("{}", sum!());
    println!("{}", sum!(9));
    println!("{}", seven() + eleven());
    bind_pair!(a = 2, b = 3);
    println!("{}", a * b);
    println!("{}", classify!(2));
    println!("{}", classify!(3));
    let small: u8 = typed!(u8, 200);
    let large: u64 = typed!(u64, 7);
    println!("{}", small + 1);
    println!("{}", large * 2);
    println!("{}", plus_one!(41));
    println!("{}", passthrough!(1 + 2 * 3));
    println!("{}", quadruple!(3));
    println!("{}", dispatch!(square 6));
    println!("{}", dispatch!(negate 6));
    println!("{}", scale::eight());
}
