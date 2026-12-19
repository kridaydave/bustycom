// kind = "pass"
// stdout = "2\n3\n4\n10\n41\n8 10 12\n9\n7\n"
// exit = 0
// notes = "a dependency's `#[macro_export]` macro invoked by path at item position, inside an `impl`, in an expression and in a function body, plus `$crate::name!` inside the dependency's own arm — the `anyhow::bail!` shape"
//
// A path invocation of another crate's macro is how a user reaches everything a
// dependency exports without importing it, and `$crate::name!` inside the
// dependency's own arms is how `anyhow::bail!` reaches `__anyhow!`. Both spellings
// were refused by name before this case existed.
// ---
mod items {
    crier::def_fn!(eight, 8);
    crier::def_fn_via_crate!(ten, 10);

    pub struct Tagged;

    impl Tagged {
        crier::def_method!(one);
    }
}

// `crate::` at item position reaches a macro this crate `#[macro_export]`ed,
// whatever order the file puts the two in.
crate::local_fn!(nine, 9);

#[macro_export]
macro_rules! local_fn {
    ($name:ident, $v:expr) => {
        fn $name() -> i64 {
            $v
        }
    };
}

use crier::say;

fn body() -> i64 {
    crier::say!(2)
}

fn main() {
    println!("{}", crier::say!(1));
    println!("{}", body());
    println!("{}", say!(3));
    println!("{}", crier::twice!(5));
    println!("{}", crier::call_through!(i64, crier::helper));
    println!("{} {} {}", items::eight(), items::ten(), items::Tagged.one());
    println!("{}", nine());
    println!("{}", crier::say!());
}
