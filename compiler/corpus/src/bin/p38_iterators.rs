// Iterator chains over a slice, an array and a vector: `iter`, `into_iter`, the
// adapters `map`, `filter`, `take`, `skip` and `rev`, the consumers `collect`
// into a `Vec`, `count`, `sum`, `for_each`, `last` and an iterator bound to a name
// that `next` advances, and a `for` loop over a chain. Every closure written here
// is valid in rustc's own `Iterator` as well — an item is a copy here and a
// reference there, so the corpus uses operators both define on either.
struct Point {
    x: i64,
    y: i64,
}

fn sum_doubled(s: &[i64]) -> i64 {
    s.iter().map(|x| x * 2).sum()
}

fn main() {
    let arr: [i64; 6] = [3, 1, 4, 1, 5, 9];

    println!("{}", sum_doubled(&arr));
    let three: [i64; 3] = [10, 20, 30];
    println!("{}", sum_doubled(&three));

    let doubled: Vec<i64> = arr.iter().map(|x| x * 2).collect();
    println!("{} {} {}", doubled.len(), doubled[0], doubled[5]);

    println!("{}", arr.iter().map(|x| x + 1).count());

    let head: Vec<i64> = arr.iter().map(|x| x * 3).take(2).collect();
    println!("{} {} {}", head.len(), head[0], head[1]);
    let tail: Vec<i64> = arr.iter().map(|x| x * 3).skip(4).collect();
    println!("{} {} {}", tail.len(), tail[0], tail[1]);
    let none_left: Vec<i64> = arr.iter().map(|x| x * 3).skip(6).collect();
    println!("{}", none_left.len());

    let back: Vec<i64> = arr.iter().map(|x| x * 2).rev().collect();
    println!("{} {}", back[0], back[5]);
    let last_two: Vec<i64> = arr.iter().map(|x| x * 2).rev().take(2).collect();
    println!("{} {}", last_two[0], last_two[1]);
    let front_two: Vec<i64> = arr.iter().map(|x| x * 2).take(2).rev().collect();
    println!("{} {}", front_two[0], front_two[1]);

    let evens: Vec<i64> = arr.into_iter().filter(|x| x % 2 == 1).collect();
    println!("{} {} {}", evens.len(), evens[0], evens[1]);
    println!("{}", arr.into_iter().filter(|x| x % 2 == 0).count());
    let odd: i64 = arr.into_iter().map(|x| x * 3).filter(|x| x % 2 == 1).sum();
    println!("{}", odd);

    println!("{}", arr.iter().map(|x| x * 2).last().unwrap_or(0));
    println!("{}", arr.iter().map(|x| x * 2).count());

    let two: [i64; 2] = [7, 8];
    let mut over = two.into_iter();
    println!("{} {} {}", over.next().unwrap_or(-1), over.next().unwrap_or(-1), over.next().unwrap_or(-1));

    let mut small: Vec<i64> = Vec::new();
    small.push(5);
    small.push(6);
    let mut by_name = small.iter();
    println!("{}", by_name.map(|x| x * 4).count());

    let mut total = 0;
    for x in arr.iter().map(|x| x * x) {
        total = total + x;
    }
    println!("{}", total);

    let window: Vec<i64> = arr.iter().map(|x| x * 10).skip(1).take(2).collect();
    println!("{} {} {}", window.len(), window[0], window[1]);

    arr.iter().for_each(|x| {
        println!("e{}", x * 2);
    });

    let mut n = 0;
    arr.iter().map(|x| x + 1).for_each(|x| {
        n = n + x;
    });
    println!("{}", n);
    println!("{} {}", small.len(), small[0]);

    // A chain over a vector of structs: each item is read out of the sequence, so a
    // field is read from the item itself.
    let mut pts: Vec<Point> = Vec::new();
    pts.push(Point { x: 1, y: 10 });
    pts.push(Point { x: 2, y: 20 });
    let weighted: i64 = pts.iter().map(|p| p.x * p.y).sum();
    println!("{}", weighted);
    let xs: Vec<i64> = pts.iter().map(|p| p.x).collect();
    println!("{} {}", xs.len(), xs[1]);
    println!("{} {}", pts.iter().map(|p| p.y).count(), pts.len());
    let floats: [f64; 3] = [1.5, 2.5, 3.0];
    let sum: f64 = floats.iter().sum();
    if sum == 7.0 {
        println!("seven");
    }
}
