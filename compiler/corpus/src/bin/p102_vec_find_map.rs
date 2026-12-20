// `find_map`: `filter_map`'s closure at `find`'s terminal. The closure sees the item
// by value — rustc's `FnMut(Self::Item) -> Option<B>` — and the first `Some` it
// answers ends the walk with that payload, so a chain that never matches answers
// `None`. Before this landed the call was refused by name (`find_map` was in the
// consumer table's neighbourhood and not in it), which is where
// `clap_builder`'s own `find_map` shapes sat.
//
// The shapes are the ones a caller writes: the answer written at a `let` and in a
// function's return position (both of which settle `B` the way rustc's inference
// does), the answer taken out with `unwrap`, an address payload out of an
// `iter()`, an owned payload, a walk behind a `filter`, an owned walk, and an
// array.

fn first_over(v: &[u8]) -> Option<u32> {
    v.iter().find_map(|x| if *x == 2 { Some(9u32) } else { None })
}

fn main() {
    let v = vec![1u8, 2, 3];
    let r: Option<u32> = v.iter().find_map(|x| if *x == 2 { Some(9u32) } else { None });
    println!("{:?}", r);
    let missed: Option<u32> = v.iter().find_map(|x| if *x == 9 { Some(1u32) } else { None });
    println!("{:?}", missed);
    println!("{}", v.iter().find_map(|x| if *x == 3 { Some((*x as u32) * 10) } else { None }).unwrap());
    let held: Option<&u8> = v.iter().find_map(|x| if *x > 1 { Some(x) } else { None });
    println!("{:?}", held);
    let owned = vec![1i64, 2, 3, 4];
    println!("{:?}", owned.into_iter().filter(|x| *x % 2 == 0).find_map(|x| if x > 2 { Some(x * 2) } else { None }));
    let names = vec![String::from("a"), String::from("bb")];
    println!("{:?}", names.iter().find_map(|s| if s.len() == 2 { Some(s.clone()) } else { None }));
    println!("{:?}", first_over(&v));
    let arr = [1u8, 2, 3];
    println!("{:?}", arr.iter().find_map(|x| if *x == 2 { Some(*x as i32 + 1) } else { None }));
}
