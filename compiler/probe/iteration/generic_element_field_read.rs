// A generic struct's field read through a loop, both lowerings. `object` is the
// element's own type parameter, so the read must take its width from the instantiation
// (`i64`), not from the template. `rustc` prints `3` twice; a build that left the field
// open spilled it at the i32 fallback width and answered a stack-shaped number.
struct Slot<E> {
    object: E,
}

fn main() {
    let v = vec![Slot { object: 3i64 }];

    let mut by_ref = 0i64;
    for s in &v {
        by_ref = by_ref + s.object;
    }
    println!("{}", by_ref);

    let mut through_map = 0i64;
    for n in v.iter().map(|s| s.object) {
        through_map = through_map + n;
    }
    println!("{}", through_map);
}
