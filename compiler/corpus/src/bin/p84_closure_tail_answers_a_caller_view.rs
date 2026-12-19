// A closure's tail that answers another item's `-> impl Trait` keeps the
// caller's view of it — clap_builder's
// `.flat_map(|x| x.args.args())` (`src/builder/command.rs:4080`) hands a
// closure a value whose type is the `impl Iterator` a callee declared, and a
// position that already holds that view must not meet it through the `Vec` the
// callee's body happened to build.
struct Args {
    items: Vec<u32>,
}

impl Args {
    fn args(&self) -> impl Iterator<Item = &u32> {
        self.items.iter()
    }
}

fn call<T, F: FnOnce() -> T>(f: F) -> T {
    f()
}

fn total(it: impl Iterator<Item = u32>) -> u32 {
    it.sum()
}

fn main() {
    let a = Args { items: vec![1u32, 2, 3] };

    // The caller's view held by a generic parameter: the closure's tail is the
    // opaque, and its answer is that opaque rather than the `Vec` behind it.
    let it = call(|| a.args());
    println!("{}", it.count());

    // The same view at a binding, then mapped and collected.
    let v: Vec<u32> = a.args().map(|x| *x).collect();
    println!("{} {}", v.len(), v[2]);

    // Passed on to a generic consumer that asks the opaque for its items.
    println!("{}", total(a.args().map(|x| *x)));

    // A closure inside a closure answering the same view.
    let outer = call(|| call(|| a.args().count()));
    println!("{outer}");
}
