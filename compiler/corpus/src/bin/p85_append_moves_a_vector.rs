// `Vec::append` — clap_builder's `sorted.append(&mut sub.get_subcommands_containing(arg))`
// (`src/builder/command.rs:4114`). Every element of the argument moves onto the back
// of the receiver and the argument is left empty, its buffer and capacity still its
// own, so a later `push` reuses them.
fn make() -> Vec<u32> {
    vec![7, 8]
}

fn subs() -> Vec<&'static str> {
    vec!["a", "bb"]
}

fn main() {
    // A bound source: its elements leave it and it is empty afterwards.
    let mut a: Vec<u32> = vec![1, 2];
    let mut b = vec![3u32];
    a.append(&mut b);
    println!("{} {}", a.len(), b.len());

    // The source is still a vector afterwards: pushing into it starts from zero.
    b.push(4);
    println!("{} {}", a.len(), b[0]);

    // A temporary behind the borrow — the shape the crate writes.
    let mut c: Vec<u32> = vec![10];
    c.append(&mut make());
    println!("{} {}", c.len(), c[2]);

    // An empty source moves nothing, and the same emptied source appended twice
    // adds nothing the second time.
    let mut d: Vec<u32> = Vec::new();
    let mut e: Vec<u32> = Vec::new();
    d.append(&mut e);
    println!("{} {}", d.len(), e.len());
    d.append(&mut a);
    d.append(&mut a);
    println!("{} {} {}", d.len(), a.len(), d[2]);

    // An element that owns its storage moves rather than being copied, and a
    // `&str` element reads the same either way.
    let mut f: Vec<String> = vec![String::from("x")];
    let mut g: Vec<String> = vec![String::from("y"), String::from("zz")];
    f.append(&mut g);
    println!("{} {} {} {}", f.len(), g.len(), f[2].len(), f[1].len());

    let mut v: Vec<&str> = vec!["z"];
    v.append(&mut subs());
    println!("{} {} {}", v.len(), v[1], v[2]);
}
