// An iterator value whose items take a buffer with them — the shape clap_builder's
// `possible_values()` answers, `["true", "false"].iter().copied().map(PossibleValue::new)`.
// The chain materialises a sequence of built items and answers it as `impl Iterator`,
// so every walk of that value hands each item *out* of the sequence: a walk that
// borrows it hands the item's words on while the sequence still names them, and both
// free the item's buffer. Each walk here owns what it took, exactly once.
struct Named {
    text: String,
}

fn names<'a>(a: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
    a.iter().map(|l| l.to_string())
}

fn rows<'a>(a: &'a [&'a [u8]]) -> impl Iterator<Item = Vec<u8>> + 'a {
    a.iter().map(|l| l.to_vec())
}

fn named<'a>(a: &'a [&'a str]) -> impl Iterator<Item = Named> + 'a {
    a.iter().map(|l| Named { text: l.to_string() })
}

fn main() {
    let a = ["x", "y", "zz"];

    println!("{}", names(&a).count());

    let kept: Vec<String> = names(&a).map(|s| s).collect();
    println!("{} {}", kept.len(), kept[2].len());

    let it = names(&a);
    let lengths: Vec<String> = it.map(|s| s.len().to_string()).collect();
    println!("{} {}", lengths.len(), lengths[0].len());

    let mut early = names(&a);
    println!("{}", early.any(|s| s == "zz"));

    let b: [&[u8]; 2] = [b"x", b"yy"];
    let flat: Vec<Vec<u8>> = rows(&b).collect();
    println!("{} {}", flat.len(), flat[1].len());

    let spread: Vec<String> = names(&a).flat_map(|s| vec![s, String::from("k")]).collect();
    println!("{}", spread.len());

    let wrapped = named(&a);
    println!("{}", wrapped.map(|n| n.text.len()).count());

    let filtered: Vec<String> = names(&a).filter(|s| s.len() == 1).collect();
    println!("{}", filtered.len());
}
