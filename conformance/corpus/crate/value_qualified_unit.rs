// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A unit struct reached through a module path is a plain value, exactly as the bare
// spelling is: `m::S` is not a constructor and not a function item.
// ---
mod m {
    pub struct S;
}

fn main() {
    let _s = m::S;
    println!("ok");
}
