// `extend` of a vector's `drain` written in the argument position —
// clap_builder's `self.args.extend(args.drain(..).map(f))` (`src/mkeymap.rs:132`).
// The argument's answer binds the run it takes out of the source before the call
// reads it, so the extension has to keep the locals the answer minted: on the
// lowered block's own `LocalId` rather than the declaration the check discarded.
fn doubled(x: u32) -> u32 {
    x * 2
}

fn make() -> Vec<u32> {
    vec![5, 6]
}

fn main() {
    // The shape the crate writes, and the shape the probe first reads.
    let mut a: Vec<u32> = vec![1];
    let mut b: Vec<u32> = vec![2, 3];
    a.extend(b.drain(..));
    println!("{:?} {}", a, b.len());

    // The same drain bound to a name first, which never went through the probe.
    let mut c: Vec<u32> = Vec::new();
    let mut d = vec![7u32, 8, 9];
    let taken = d.drain(..);
    c.extend(taken);
    println!("{:?} {}", c, d.len());

    // A drain mapped on its way across, and a range narrower than the whole.
    let mut e: Vec<u32> = vec![10];
    let mut f = vec![1u32, 2, 3];
    e.extend(f.drain(..).map(|x| x * 2));
    println!("{:?} {:?}", e, f);
    let mut f2 = vec![1u32, 2, 3];
    e.extend(f2.drain(0..1));
    e.extend(f2.drain(..=0));
    println!("{:?} {:?}", e, f2);

    // A function named rather than closed over, which is the crate's own spelling.
    let mut g: Vec<u32> = Vec::new();
    let mut h = vec![4u32, 5];
    g.extend(h.drain(..).map(doubled));
    println!("{:?} {:?}", g, h);

    // The paths the probe keeps: another vector is one copy, a walk is a push each,
    // and an element that owns its buffer moves rather than being copied.
    let mut i: Vec<u32> = vec![1];
    let j = make();
    i.extend(j);
    i.extend(make());
    i.extend(0..2);
    println!("{:?} {}", i, i.len());

    let mut k: Vec<String> = Vec::new();
    let mut l: Vec<String> = vec![String::from("x"), String::from("yy")];
    k.extend(l.drain(..));
    println!("{} {} {}", k.len(), l.len(), k[1].len());

    // An emptied source drained a second time adds nothing.
    let mut m: Vec<u32> = Vec::new();
    let mut n: Vec<u32> = Vec::new();
    m.extend(n.drain(..));
    m.extend(n.drain(..));
    println!("{} {}", m.len(), n.len());
}
