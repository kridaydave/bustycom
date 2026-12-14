// kind = "pass"
// stdout = "true 3\nfalse 3\nfalse 5\nfalse 1\nSome(1) 2\nSome(1)\nNone\n1\n"
// exit = 0
//
// The three consumers that stop asking: `any` stops at the first item that
// passes, `all` at the first that does not, `position` at the first that passes
// and answers where it was. Each closure counts its own calls, so a consumer
// that walked the whole sequence instead of stopping prints a larger count —
// rustc's laziness is the oracle, and the numbers are printed beside the answers.
// ---
fn main() {
    let v: [i64; 5] = [3, 1, 4, 1, 5];

    let mut asked = 0;
    let hit = v.into_iter().any(|x| {
        asked = asked + 1;
        x == 4
    });
    println!("{} {}", hit, asked);

    let mut stopped = 0;
    let every = v.into_iter().all(|x| {
        stopped = stopped + 1;
        x % 2 == 1
    });
    println!("{} {}", every, stopped);

    let mut walked = 0;
    let none = v.into_iter().any(|x| {
        walked = walked + 1;
        x == 99
    });
    println!("{} {}", none, walked);

    let mut whole = 0;
    let never = v.into_iter().all(|x| {
        whole = whole + 1;
        x == 99
    });
    println!("{} {}", never, whole);

    let mut checked = 0;
    let at = v.into_iter().position(|x| {
        checked = checked + 1;
        x == 1
    });
    println!("{:?} {}", at, checked);

    println!("{:?}", v.into_iter().filter(|x| x % 2 == 1).position(|x| x == 1));
    println!("{:?}", v.into_iter().position(|x| x == 99));

    println!("{}", v.into_iter().take(3).skip(1).position(|x| x == 4).unwrap_or(9));
}
