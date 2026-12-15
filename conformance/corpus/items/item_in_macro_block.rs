// kind = "pass"
// stdout = "3\n9\n42\n7\n"
// exit = 0
//
// An item an arm writes is an item of the block the arm expanded to, and the code
// beside it in that block names it: `static FN` read by a transcriber-supplied
// initialiser, a `fn` the same expansion declares and calls, and a `struct` with an
// `impl` written beside it. rustc gives a block's items the block's scope, and the
// name is visible to the whole arm — including the statements above the item and
// the `impl` whose header names a type the arm declared.
//
// Every one of these was `E0425 cannot find value` here: the driver hoisted the
// items a body *wrote* and never the ones an arm wrote, because the hoist ran
// before expansion and read the body from its span, where the text is `m!()`.
// ---
macro_rules! plain {
    () => {{
        static FN: u8 = 3;
        println!("{}", FN);
    }};
}

macro_rules! from_transcriber {
    ($x:expr) => {{
        static FN: u8 = $x;
        println!("{}", FN);
    }};
}

macro_rules! declares_a_function {
    () => {{
        fn twice(x: u8) -> u8 {
            x + x
        }
        println!("{}", twice(21));
    }};
}

macro_rules! declares_a_type {
    () => {{
        struct Point {
            n: u8,
        }
        impl Point {
            fn get(&self) -> u8 {
                self.n
            }
        }
        let p: Point = Point { n: 7 };
        println!("{}", p.get());
    }};
}

fn main() {
    plain!();
    from_transcriber!(9);
    declares_a_function!();
    declares_a_type!();
}
