// kind = "pass"
// stdout = "SS 2\n83 83\ni\u0307 2\n105 775\nFFL 3\n\u0391\u0342\u0399 3\n913 834 921\nA 1\n\u03c3 1\n1\n"
// exit = 0
//
// 102 uppercase scalars and one lowercase scalar map to more than one scalar.
// `char::to_uppercase`/`to_lowercase` carry every scalar of the expansion, so
// both the text and the count move: a one-scalar answer printed `ß` and `1`
// where rustc prints `SS` and `2`.
//
// This row prints the text AND the scalars, so an answer that keeps the first
// scalar and loses the rest is visibly different rather than merely other, and
// `count` after one `next` is what is left (1), as rustc's `Iterator::count` is.
// ---
fn main() {
    println!("{} {}", 'ß'.to_uppercase(), 'ß'.to_uppercase().count());
    let mut sharp = 'ß'.to_uppercase();
    let a = sharp.next().unwrap() as u32;
    let b = sharp.next().unwrap() as u32;
    println!("{} {}", a, b);
    println!("{} {}", 'İ'.to_lowercase(), 'İ'.to_lowercase().count());
    let mut dotted = 'İ'.to_lowercase();
    let p = dotted.next().unwrap() as u32;
    let q = dotted.next().unwrap() as u32;
    println!("{} {}", p, q);
    println!("{} {}", 'ﬄ'.to_uppercase(), 'ﬄ'.to_uppercase().count());
    println!("{} {}", 'ᾷ'.to_uppercase(), 'ᾷ'.to_uppercase().count());
    let mut iota = 'ᾷ'.to_uppercase();
    let x = iota.next().unwrap() as u32;
    let y = iota.next().unwrap() as u32;
    let z = iota.next().unwrap() as u32;
    println!("{} {} {}", x, y, z);
    println!("{} {}", 'a'.to_uppercase(), 'a'.to_uppercase().count());
    println!("{} {}", 'Σ'.to_lowercase(), 'Σ'.to_lowercase().count());
    let mut spent = 'ß'.to_uppercase();
    spent.next();
    println!("{}", spent.count());
}

