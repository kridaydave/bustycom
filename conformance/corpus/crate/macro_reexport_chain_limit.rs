// kind = "refuse"
// code = "BUSTY002"
// phrase = "more than 8 re-exports"
// stdout = "7\n"
// exit = 0
// ---
// A re-export chain longer than this build follows is refused *as a limit*, not as
// an unresolved import: rustc follows it and prints `7` (the `stdout` this case
// declares), so `E0432` would claim it refuses a program it accepts. Twelve hops
// here, one name each, every hop a `pub(crate) use` of the previous module's name.
macro_rules! m0 {
    () => {
        7
    };
}
pub(crate) use m0 as mac0;

mod a2 {
    pub(crate) use crate::mac0;
}
mod a3 {
    pub(crate) use crate::a2::mac0;
}
mod a4 {
    pub(crate) use crate::a3::mac0;
}
mod a5 {
    pub(crate) use crate::a4::mac0;
}
mod a6 {
    pub(crate) use crate::a5::mac0;
}
mod a7 {
    pub(crate) use crate::a6::mac0;
}
mod a8 {
    pub(crate) use crate::a7::mac0;
}
mod a9 {
    pub(crate) use crate::a8::mac0;
}
mod a10 {
    pub(crate) use crate::a9::mac0;
}
mod a11 {
    pub(crate) use crate::a10::mac0;
}
mod a12 {
    pub(crate) use crate::a11::mac0;
}

mod user {
    use crate::a12::mac0;

    pub fn f() -> i32 {
        mac0!()
    }
}

fn main() {
    println!("{}", user::f());
}
