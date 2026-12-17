// kind = "pass"
// stdout = "2 [\"a\", \"bc\"]\n[(0, \"a\"), (1, \"bc\")]\n[\"a\", \"bc\"]\n2 [(\"a\", \"a\"), (\"bc\", \"bc\")]\nSome(\"bc\")\n[\"0:a\", \"1:bc\"]\n0 a 1\n1 bc 2\n[(0, 10), (1, 20)] 30\n"
// exit = 0
//
// ---
// `slice::Iter<'a, T>`'s item is `&'a T` for every `T`, so an element that is
// already a reference is addressed as well: `words.iter()` over a `Vec<&str>` is
// `&&str`, and `enumerate` pairs that item into `(usize, &&str)`.
//
// The chain handed the source's element itself whenever the element was already a
// reference — one layer short — so the pair arrived as `(usize, &str)` and
// `collect::<Vec<(usize, &&str)>>()` was refused `E0277` on a program rustc runs.
// `expr/iter_item_reference.rs` pins the value element (`Vec<i64>` → `&i64`) and
// every other chain row in the corpus stays on it, which is how the short layer
// survived: `enumerate` over a value composes, and the reference element is the
// pair that differs.
//
// Each row reads the layer the program wrote: the collection, `enumerate`'s pair,
// `copied` — which takes `&&str` to `&str` and was refused `&str: Copy` while the
// item was short — `zip`'s pair, `find`'s option, a destructuring `map`, and a
// `for` head's `s` printed and measured. The last two lines are the value-element
// control: `Vec<i64>` pairs with `&i64`, not `&&i64`.
//
// The doubled layer is written `&&str`, the spelling the programs that hit this
// wall write. It used to be `& &str`: the fast body parser read `&&` as one token
// and had no arm for it in a type position, so this file's bodies were handed to
// `syn` and never reached the fast tree `every_corpus_body_parses_the_same_both_ways`
// (in `crates/busty-syntax/tests/fast_body_diff.rs`) holds them to. That gap is
// closed, and these spellings are the case that keeps it closed.
//
// The refusal direction is `expr/iter_enumerate_reference_item_refused.rs`.
fn main() {
    let words: Vec<&str> = vec!["a", "bc"];

    let all: Vec<&&str> = words.iter().collect();
    println!("{} {:?}", all.len(), all);

    let pairs: Vec<(usize, &&str)> = words.iter().enumerate().collect();
    println!("{:?}", pairs);

    let copied: Vec<&str> = words.iter().copied().collect();
    println!("{:?}", copied);

    let zipped: Vec<(&&str, &&str)> = words.iter().zip(words.iter()).collect();
    println!("{} {:?}", zipped.len(), zipped);

    let found: Option<&&str> = words.iter().find(|s| **s == "bc");
    println!("{:?}", found);

    let tagged: Vec<String> = words.iter().enumerate().map(|(i, s)| format!("{}:{}", i, s)).collect();
    println!("{:?}", tagged);

    for (i, s) in words.iter().enumerate() {
        println!("{} {} {}", i, s, s.len());
    }

    let nums: Vec<i64> = vec![10, 20];
    let npairs: Vec<(usize, &i64)> = nums.iter().enumerate().collect();
    println!("{:?} {}", npairs, nums.iter().copied().sum::<i64>());
}
