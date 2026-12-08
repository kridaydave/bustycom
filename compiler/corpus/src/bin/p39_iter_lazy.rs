// Where an adapter pulls from: `take` asks the sequence for one item at a time and
// stops asking, so a `map` or `filter` written above it runs exactly as often as
// rustc's does — not once more, and never at all when the limit is zero. `skip`
// pulls and discards, so a `map` above it runs for the skipped items too. Each
// closure counts its own calls, and the counts are printed with the items, so a
// chain that runs a closure one time too many prints a different number.
fn main() {
    let src: [i64; 4] = [1, 2, 3, 4];

    let mut mapped = 0;
    let head: Vec<i64> = src.iter().map(|x| { mapped = mapped + 1; x * 2 }).take(2).collect();
    println!("{} {} {}", head.len(), head[1], mapped);

    let mut tested = 0;
    let even: Vec<i64> = src.into_iter().filter(|x| { tested = tested + 1; x % 2 == 0 }).take(1).collect();
    println!("{} {} {}", even.len(), even[0], tested);

    let mut nothing = 0;
    let none: Vec<i64> = src.iter().map(|x| { nothing = nothing + 1; x * 1 }).take(0).collect();
    println!("{} {}", none.len(), nothing);

    let mut whole = 0;
    let every: Vec<i64> = src.iter().map(|x| { whole = whole + 1; x + 1 }).collect();
    println!("{} {} {}", every.len(), every[3], whole);

    let mut skipped = 0;
    let after: Vec<i64> = src.iter().map(|x| { skipped = skipped + 1; x * 1 }).skip(3).collect();
    println!("{} {} {}", after.len(), after[0], skipped);

    let mut twice = 0;
    let window: Vec<i64> = src.iter().map(|x| { twice = twice + 1; x * 10 }).skip(1).take(2).collect();
    println!("{} {} {}", window.len(), window[0], twice);
}
