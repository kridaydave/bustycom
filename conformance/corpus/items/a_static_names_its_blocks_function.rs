// kind = "pass"
// stdout = "5\n7\n"
// exit = 0
//
// A `static` a body declares is initialised with a name that body's block wrote: the
// `fn helper` beside it, and the same pair written by a macro arm. The constant
// folder resolved names with the module's path table alone, so both were
// `constant expression required: … which this evaluation cannot resolve` — `memchr`
// hits it as `static FN: AtomicPtr<()> = AtomicPtr::new(detect as Fn)` inside
// `unsafe_ifunc!`, where `detect` is the arm's own `fn`.
//
// The two halves are different scopes on purpose: the first names a `fn` the body
// wrote, the second one a transcriber wrote, and the second does not exist at all
// until the arm expands.
// ---
macro_rules! slot {
    () => {{
        fn twice(n: u32) -> u32 {
            n + n
        }
        static G: fn(u32) -> u32 = twice;
        println!("{}", G(3) + 1);
    }};
}

fn main() {
    fn helper() -> u32 {
        5
    }
    static F: fn() -> u32 = helper;
    println!("{}", F());

    slot!();
}
