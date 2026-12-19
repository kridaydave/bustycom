// The item an `Option<&T>` hands out by value — clap_builder's
// `self.ext.get::<ValueHint>().copied()` (`src/builder/arg.rs:4374`). rustc's
// `copied` is `map(|x| *x)` and its `cloned` is `map(|x| x.clone())`: the item is
// read out of the address the payload names, and the answer is `Option<T>` whose
// `None` arm reads no payload at all.
#[derive(Clone, Copy)]
struct Hint {
    rank: u32,
}

struct Label {
    text: String,
}

fn main() {
    let n: u32 = 4;
    let held: Option<&u32> = Some(&n);
    println!("{}", held.copied().unwrap());
    let empty: Option<&u32> = None;
    println!("{}", empty.copied().is_none());

    // A `Clone` whose body this build does write: a `String` payload's bytes
    // copied into an allocation of their own.
    let owned = String::from("clap");
    let label: Option<&String> = Some(&owned);
    let copied: Option<String> = label.cloned();
    println!("{} {}", copied.unwrap().len(), owned.len());

    // A reference payload is the item itself.
    let text: &str = "ab";
    let twice: Option<&&str> = Some(&text);
    println!("{}", twice.copied().unwrap());

    // The shared borrow of a mutable one — `Option<&mut T>` is the same shape,
    // its payload read by value.
    let mut m: u32 = 9;
    let writable: Option<&mut u32> = Some(&mut m);
    println!("{}", writable.copied().unwrap());

    // A `Copy` payload's `cloned` is the same read.
    let hint = Hint { rank: 2 };
    let by_ref: Option<&Hint> = Some(&hint);
    let owned_hint: Option<Hint> = by_ref.cloned();
    println!("{}", owned_hint.unwrap().rank);

    // The payload's own value is untouched by the copy: nothing here moves.
    let grown = Label { text: String::from("still here") };
    let seen: Option<&Label> = Some(&grown);
    println!("{} {}", seen.is_some(), grown.text.len());
}
