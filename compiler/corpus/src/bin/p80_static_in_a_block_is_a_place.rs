// A `static` written inside a block has the program's storage wherever its item
// sits — clap_builder's `get_value_parser` (`src/builder/arg.rs:4487`) declares
// `static DEFAULT: ValueParser` in the `else` arm of an `if let` and hands back
// `&DEFAULT`. rustc's temporary-lifetime rule never sees a static's name as a
// temporary, so the borrow is a place in every position: at the top of a body, in
// a nested block, in the tail of a block, and in an arm of an `if`.
struct V {
    n: u32,
}

static MODULE: V = V { n: 1 };

fn module_static() -> &'static V {
    &MODULE
}

fn tail_block() -> &'static V {
    {
        static IN_TAIL: V = V { n: 2 };
        &IN_TAIL
    }
}

fn else_arm(flag: bool) -> &'static V {
    if flag {
        static YES: V = V { n: 3 };
        &YES
    } else {
        static NO: V = V { n: 4 };
        &NO
    }
}

fn body_static() -> &'static V {
    static IN_BODY: V = V { n: 5 };
    &IN_BODY
}

fn main() {
    println!("{} {} {}", module_static().n, tail_block().n, else_arm(true).n);
    println!("{} {}", else_arm(false).n, body_static().n);

    // One static is one address: two calls through the block static name the same
    // storage, as they do under rustc.
    let p = tail_block();
    let q = tail_block();
    println!("{}", (p as *const V) == (q as *const V));

    // The static is a place the whole block sees, not only its tail.
    println!("{}", else_arm(false).n + tail_block().n);
}
