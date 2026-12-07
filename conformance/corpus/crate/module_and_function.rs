// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A module lives in the type namespace, so a module and a function of the same
// name are both legal. This program pins the module-declared-first order; the
// other order is the same rule and is not a second row.
// ---
mod twice {
    pub fn double(n: i32) -> i32 {
        n * 2
    }
}

fn twice(n: i32) -> i32 {
    twice::double(n) + 1
}

fn main() {
    println!("{}", twice(1));
}
