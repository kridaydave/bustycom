// kind = "pass"
// stdout = "64 32 64\n"
// exit = 0
//
// ryu's `Buffer::format<F: Float>` calls a method its own `Float` trait declares on
// a receiver whose type is a float. The float builtin table answered for the
// receiver first and refused a name it does not carry — `BUSTY002 a float method
// this build does not implement` — so the impl in scope was never asked, and every
// call through the trait was refused.
//
// Precedence is rustc's: the float's own (builtin) methods are the inherent ones
// and win where they hold the name, and a name they do not hold is looked up in the
// impls in scope, through the same dispatch a `u64` receiver already gets. The call
// at a builtin name is the neighbouring case.
// ---
trait One: Copy {
    fn one(self) -> u32;
}

impl One for f64 {
    fn one(self) -> u32 {
        64
    }
}

impl One for f32 {
    fn one(self) -> u32 {
        32
    }
}

fn take<X: One>(x: X) -> u32 {
    x.one()
}

fn main() {
    let v: f64 = 2.5;
    println!("{} {} {}", take(1.5f64), take(1.5f32), v.one());
}
