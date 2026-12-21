//! `Iterator::cloned` over an item that *owns* its storage: rustc's `cloned` is
//! `map(|x| x.clone())`, so a `String` or a struct holding one is deep-copied and
//! the sequence it came from still owns its own bytes.

#[derive(Clone)]
struct Inner {
    name: String,
    count: u8,
}

#[derive(Clone)]
struct Outer {
    inner: Inner,
    tag: &'static str,
}

fn numbers(v: &[i32]) -> Vec<i32> {
    v.iter().cloned().collect()
}

fn texts(v: &[String]) -> Vec<String> {
    v.iter().cloned().collect()
}

fn structs(v: &[Inner]) -> Vec<Inner> {
    v.iter().cloned().collect()
}

fn nested(v: &[Outer]) -> Vec<Outer> {
    v.iter().cloned().collect()
}

fn main() {
    let nums = vec![1, 2, 3];
    // A `Copy` item is still the byte read, not a `Clone` call.
    let copied: Vec<i32> = nums.iter().copied().collect();
    println!("copied {} {} {}", copied[0], copied[1], copied[2]);
    let cloned_numbers = numbers(&nums);
    println!("numbers {} {}", cloned_numbers.len(), cloned_numbers[2]);

    let names = vec![String::from("alpha"), String::from("beta")];
    let owned = texts(&names);
    println!("texts {} {} {}", owned.len(), owned[0], owned[1]);
    // The original keeps its own buffer: a header copy would have released it twice.
    println!("still {} {}", names[0].len(), names[0]);

    let inners = vec![Inner { name: String::from("one"), count: 1 }, Inner { name: String::from("two"), count: 2 }];
    let cloned = structs(&inners);
    let first = &cloned[0];
    let second = &cloned[1];
    println!("structs {} {} {}", cloned.len(), first.name, second.count);
    let before = &inners[0];
    let later = &inners[1];
    println!("origin {} {}", before.name, later.count);

    let outers = vec![Outer { inner: Inner { name: String::from("deep"), count: 9 }, tag: "t" }];
    let deep = nested(&outers);
    let one = &deep[0];
    let inner = &one.inner;
    println!("deep {} {} {}", deep.len(), inner.name, one.tag);
    let zero = &outers[0];
    let kept = &zero.inner;
    println!("kept {}", kept.name);

    // The same step in a `for` head, which walks the chain the adaptor built.
    let mut sum = 0;
    for item in names.iter().cloned() {
        sum = sum + item.len();
    }
    println!("sum {}", sum);
}
