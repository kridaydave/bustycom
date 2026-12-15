// kind = "pass"
// stdout = "bytes 294 turns 3\ntotal 39\nseen 6\npairs 46\npoints 11\n"
// exit = 0
//
// The head of a `for` loop is a pattern, and these are the shapes a crate writes
// when the item already carries what the body needs: `&b` takes the byte out of
// the borrow instead of naming the borrow itself, `(a, n)` takes the pair apart,
// and `Point { x, y }` names the fields it reads. memchr writes the first —
// `for &b in needle` in `src/arch/all/twoway.rs:657` — and the loop needed no
// other surface for it: over a `&[u8]`, over a `&Vec` and over an array behind an
// `&` each item is destructured, and the head that names nothing (`_`) and the
// head that names something mutably are the two control rows, so a head with a
// binding in it reaches the binder that `match` uses and not a second copy of it.
//
// `for (i, &b) in needle.iter().enumerate()` is not here yet: over a slice the
// chain's item is the element by value, so the pair `enumerate` makes is
// `(usize, u8)` and no `&` in the head can match it. That is the next unit.
// ---
struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let needle: &[u8] = b"abc";
    let mut bytes = 0u32;
    let mut turns = 0usize;
    for &b in needle {
        bytes += b as u32;
        turns += 1;
    }
    println!("bytes {} turns {}", bytes, turns);

    let v = vec![4i64, 5];
    let mut total = 0i64;
    for &n in &v {
        total += n;
    }
    let a = [10i64, 20];
    for &x in &a {
        total += x;
    }
    println!("total {}", total);

    let points = vec![1i64, 2, 3];
    let mut seen = 0i64;
    for _ in points.iter() {
        seen += 1;
    }
    for mut q in points.iter().enumerate() {
        seen += q.0 as i64;
    }
    println!("seen {}", seen);

    let pairs = vec![(1i64, 2i64), (3, 4)];
    let mut mixed = 0i64;
    for (a, n) in pairs {
        mixed += a * 10 + n;
    }
    println!("pairs {}", mixed);

    let corners = vec![Point { x: 1, y: 2 }, Point { x: 3, y: 5 }];
    let mut summed = 0i64;
    for Point { x, y } in corners {
        summed += (x + y) as i64;
    }
    println!("points {}", summed);
}
