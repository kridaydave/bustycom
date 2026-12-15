// kind = "pass"
// stdout = "2 1 12 true true\n1 2\n"
// exit = 0
//
// ---
// A chain's closure may declare its parameter as a *reference* — `filter(|n: &u16|
// *n % 2 == 1)` — which is what rustc's `Iterator` methods hand it, and which is how
// everyone writes them. A chain carries the item rustc carries, so `iter()` over a
// borrowed sequence hands `&T` and the step above — `map` — hands what its closure
// answered; a closure that declares a pointer is passed one. Before that rule, a
// closure that declared a pointer was called with the value: the body then
// dereferenced a payload that was never an address. Over `u16` that crashed the
// program (SIGSEGV, no diagnostic); over `&&str` and `&Item` it read a neighbouring
// word and answered wrongly, which is worse than the crash because the answer
// looked plausible.
//
// The rule is now "the closure's declared parameter decides how the item is passed",
// so every spelling below runs and matches rustc: `map`, `filter`, `any` and `all`
// over `u16`, a `&&str` filter over text, and a `&u16` filter over an item read out
// of a struct field. The by-value control is `chain_closure_takes_value.rs`.
//
// The `&&str` spelling (`filter(|s: &&str| …)` over `&str` items) is left out
// deliberately: the zero-`syn` front end refuses that closure parameter
// ("expected an identifier, found `&&`"), so it cannot serve as a corpus row until
// the fast parser reads a doubly-borrowed parameter type.
struct Item {
    n: u16,
}

fn main() {
    let odds: Vec<u16> = vec![1, 2, 3, 4];
    let kept: Vec<u16> = odds.iter().map(|x| x + 0).filter(|n: &u16| *n % 2 == 1).collect();
    let doubled: Vec<u16> = odds.iter().map(|x: &u16| *x + 10).collect();
    let any_even = odds.iter().any(|n: &u16| *n % 2 == 0);
    let all_small = odds.iter().all(|n: &u16| *n < 9);
    println!("{} {} {} {} {}", kept.len(), kept[0], doubled[1], any_even, all_small);

    let items = vec![Item { n: 1 }, Item { n: 2 }];
    let big: Vec<u16> = items.iter().map(|i| i.n).filter(|n: &u16| *n > 1).collect();
    println!("{} {}", big.len(), big[0]);
}
