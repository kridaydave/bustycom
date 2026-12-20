// `contains`, `reverse`, `swap_remove`, `split_off` and `retain_mut` — the rest
// of the sequence surface clap_builder's `unroll_args_in_group` walks
// (`src/builder/command.rs:5068`, `args.contains(n)` over a `Vec<Id>`).
//
// One mechanism per family, each on an element that copies by reading it and on
// one that owns a buffer: `contains` compares bytes for a number and calls the
// element's own `PartialEq::eq` for a struct (and compares at what a reference
// points at, which is rustc's `PartialEq for &T`); `reverse` exchanges two ends
// per turn, so nothing is copied; `swap_remove` puts the last element in the hole
// and takes the slot out; `split_off` moves each element into the answer once;
// and `retain_mut` hands the closure a `&mut T` while it compacts. Every line
// prints what rustc prints.

#[derive(PartialEq)]
struct Id {
    name: u8,
}

fn main() {
    let ids = vec![Id { name: 1 }, Id { name: 2 }];
    println!("{} {}", ids.contains(&Id { name: 2 }), ids.contains(&Id { name: 9 }));

    let numbers = vec![1i64, 2, 3];
    println!("{} {}", numbers.contains(&2), numbers.contains(&4));

    let bytes: Vec<u8> = vec![7u8, 8];
    println!("{}", bytes.contains(&8u8));

    let first = Id { name: 1 };
    let second = Id { name: 2 };
    let refs = vec![&first, &second];
    let want = &second;
    println!("{}", refs.contains(&want));

    let mut order = vec![1i64, 2, 3, 4];
    order.reverse();
    println!("{:?}", order);

    let mut owned: Vec<String> = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    owned.reverse();
    println!("{:?}", owned);

    let mut taken = vec![10i64, 20, 30];
    let got = taken.swap_remove(0);
    println!("{} {:?}", got, taken);

    let mut split = vec![1i64, 2, 3];
    let tail = split.split_off(1);
    println!("{:?} {:?}", split, tail);

    let mut moved: Vec<String> = vec!["p".to_string(), "q".to_string()];
    let moved_tail = moved.split_off(1);
    println!("{:?} {:?}", moved, moved_tail);

    let mut kept = vec![1i64, 2, 3];
    kept.retain_mut(|x| {
        *x += 10;
        *x > 12
    });
    println!("{:?}", kept);

    let mut words: Vec<String> = vec!["keep".to_string(), "go".to_string()];
    words.retain_mut(|s| s.len() > 3);
    println!("{:?}", words);
}
