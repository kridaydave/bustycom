// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A private item is readable from the module's own descendants: the other half of
// `E0603`, and the half a resolver that refused every private read would get wrong.
// ---
mod outer {
    fn hidden() -> i32 {
        7
    }

    pub mod inner {
        pub fn call() -> i32 {
            super::hidden()
        }
    }
}

fn main() {
    println!("{}", outer::inner::call());
}
