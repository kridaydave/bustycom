// kind = "pass"
// stdout = "pop some 9\npop2 some 7\npop3 none\nlen 0\nfirst none\nnext_back some 9\nstr some hi\nstr2 none\n8 8\n"
// exit = 0
// ---
// `pop` on a `Vec<&T>`: the element is a reference, so the answer is
// `Option<&T>` — the niche'd one-word option — and not an `Option` of a payload
// type no source can spell. Both spellings of the call are here, because they used
// to disagree: `let got = v.pop()` answered `Option<{ref}>` (a tag beside a
// pointer, 16 bytes) while `let got: Option<&T> = v.pop()` was the `E0308` this
// case's sibling pins, and the unannotated program's copy of that 16-byte value
// moved 32 bytes — 24 because an element row standing for a reference was sized as
// a container's three words — reading and writing past its own slot. It printed the
// element and then died in `free()`, which is the worst shape a defect can take.
//
// The last line is the representation itself: `Option<&u8>` and `Option<&String>`
// are eight bytes, rustc's answer, because the null data word is the whole tag.
// `next_back` prints the item without a deref on purpose: this build's `iter()`
// hands `&T` where rustc hands `&&T` for an element that is already a reference
// (`item_of`'s own rule), so the depth is that model's and the bytes are the pin.
fn main() {
    let a = 7u8;
    let b = 9u8;
    let mut v: Vec<&u8> = Vec::new();
    v.push(&a);
    v.push(&b);
    let got = v.pop();
    match got {
        Some(r) => println!("pop some {}", *r),
        None => println!("pop none"),
    }
    let got2: Option<&u8> = v.pop();
    match got2 {
        Some(r) => println!("pop2 some {}", *r),
        None => println!("pop2 none"),
    }
    let got3 = v.pop();
    match got3 {
        Some(r) => println!("pop3 some {}", *r),
        None => println!("pop3 none"),
    }
    println!("len {}", v.len());
    match v.first() {
        Some(r) => println!("first some {}", **r),
        None => println!("first none"),
    }
    let walk: Vec<&u8> = vec![&a, &b];
    let mut it = walk.iter();
    match it.next_back() {
        Some(r) => println!("next_back some {}", r),
        None => println!("next_back none"),
    }
    let s = String::from("hi");
    let mut w: Vec<&String> = Vec::new();
    w.push(&s);
    let p = w.pop();
    match p {
        Some(r) => println!("str some {}", r),
        None => println!("str none"),
    }
    let q: Option<&String> = w.pop();
    match q {
        Some(r) => println!("str2 some {}", r),
        None => println!("str2 none"),
    }
    println!("{} {}", std::mem::size_of::<Option<&u8>>(), std::mem::size_of::<Option<&String>>());
}
