// kind = "pass"
// stdout = "21\n"
// exit = 0
//
// `pub(crate)` across modules, a private function read by its own module, and `crate::`
// as a path prefix in expression position.
// ---
mod util {
    pub(crate) fn base() -> i32 {
        10
    }

    fn hidden() -> i32 {
        1
    }

    pub fn visible() -> i32 {
        hidden() + base()
    }
}

mod app {
    pub fn run() -> i32 {
        crate::util::base() + crate::util::visible()
    }
}

fn main() {
    println!("{}", app::run());
}
