// kind = "pass"
// stdout = "3\n9\n7\n74\n"
// exit = 0
//
// An item an arm writes belongs to the module the body that invoked the arm was
// written in. `inner::plain!()` declares `static FN` beside its own `println!`, and
// `outer::deeper::doubled!()` declares both a `static` and a `fn`; the names are
// readable in the arm that wrote them and in no other module.
//
// Every one of these was `E0425 cannot find value` here while the same program at
// the crate root compiled: the hoist of expansion-declared items walked the crate
// root's item list only, so an item an arm wrote inside a body a module held was
// never hoisted at all. Hoisting it to the crate root instead is the other wrong
// answer — the body that declared it would still not see the name, because it
// resolves in its own module's namespaces.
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

macro_rules! doubled {
    () => {{
        static FN: u8 = 7;
        fn twice(x: u8) -> u8 {
            x + x
        }
        println!("{}", FN);
        println!("{}", twice(37));
    }};
}

mod inner {
    pub fn plain_here() {
        plain!();
    }

    pub fn with_a_transcriber() {
        from_transcriber!(9);
    }
}

mod outer {
    pub mod deeper {
        pub fn doubled_here() {
            doubled!();
        }
    }
}

fn main() {
    inner::plain_here();
    inner::with_a_transcriber();
    outer::deeper::doubled_here();
}
