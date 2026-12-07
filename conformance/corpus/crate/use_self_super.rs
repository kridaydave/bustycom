// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `super::` and `self::` inside an inline module, and a `pub(super)` item read from
// the module its visibility names: the two path prefixes that are not names.
// ---
mod outer {
    pub(super) fn shared() -> i32 {
        5
    }

    pub mod inner {
        pub fn call() -> i32 {
            super::shared() + self::local()
        }

        fn local() -> i32 {
            2
        }
    }
}

fn main() {
    println!("{}", outer::inner::call());
}
