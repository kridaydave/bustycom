// kind = "pass"
// stdout = "4 5 7\n6 10 42\ntri 43 7\n8 1 2\n2 3 5 4 5\n"
// exit = 0
// notes = "a `#[macro_export]` macro of the crate `voice` invoked through a glob import, an alias, a root import and a path, plus `$crate`, a fragment repetition and a macro-defined macro — all from the metadata image"
//
// The dependency is a manifest below the case root, reached by the root's
// `[dependencies] path` entry: `voice` exports five macros from a submodule, and
// this crate reaches them four ways — `use voice::*;` in one module, an alias in
// another, a root import, and the path `voice::shout!`. Two modules import the
// same name at once, and two functions import it in their own blocks.
// ---
mod globbed {
    use voice::*;
    pub fn f() -> i32 {
        shout!(3)
    }
}
mod aliased {
    use voice::shout as yell;
    pub fn f() -> i32 {
        yell!(4)
    }
}

// A second module importing the same macro: each module binds its own copy, so the
// later `use` must not shadow the earlier module's binding.
mod twinned {
    use voice::shout;
    pub fn f() -> i32 {
        shout!(1)
    }
}

mod twinned_again {
    use voice::shout;
    pub fn f() -> i32 {
        shout!(2)
    }
}

// A `use` written inside a block is scoped to that block, plain and aliased.
fn in_a_body() -> i32 {
    use voice::shout;
    shout!(3)
}

fn aliased_in_a_body() -> i32 {
    use voice::shout as hush;
    hush!(4)
}
use voice::crate_root;
use voice::{impl_methods, make_fn, shout, sum_frag, twice, use_helper};

crate_root! {}
make_fn!(eight, 8);

struct Tagged;

impl Tagged {
    impl_methods!(one => 1, two => 2);
}

fn main() {
    println!("{} {} {}", globbed::f(), aliased::f(), shout!());
    println!("{} {} {}", sum_frag!(1, 2, 3), twice!(5), use_helper!());
    println!("tri {} {}", tri!(2), voice::early());
    println!("{} {} {}", eight(), Tagged.one(), Tagged.two());
    println!("{} {} {} {} {}", twinned::f(), twinned_again::f(), aliased::f(), in_a_body(), aliased_in_a_body());
}
