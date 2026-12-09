// kind = "pass"
// stdout = "8\n9\nround 1 9\nround 2 9\n2\n"
// exit = 0
//
// `while let` as the loop it means: the pattern decides each round, `continue`
// re-tests it, `break` leaves it, and a chain hands the loop's `break` to either
// clause so a plain condition can end the loop as well.
// ---
fn main() {
    let mut total = 0;
    let mut feed: Option<i64> = Some(2);
    while let Some(v) = feed {
        total = total + v;
        feed = if total < 8 { Some(total) } else { None };
    }
    println!("{total}");

    let mut odds = 0;
    let mut next: Option<i64> = Some(1);
    while let Some(v) = next {
        next = if v < 5 { Some(v + 1) } else { None };
        if v % 2 == 0 {
            continue;
        }
        odds = odds + v;
    }
    println!("{odds}");

    let more: Option<i64> = Some(9);
    let mut tick = 0;
    while let Some(v) = more && tick < 3 {
        tick = tick + 1;
        println!("round {tick} {v}");
        if tick == 2 {
            break;
        }
    }
    println!("{tick}");
}
