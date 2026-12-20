// kind = "pass"
// stdout = "[5, 4, 3, 2, 1]\n[4, 3, 2, 1]\n[]\n[\"c\", \"b\", \"a\"]\n10 [30, 20]\ny [\"x\", \"z\"]\n[1, 2] [3, 4]\n[] [1, 2]\n[\"p\"] [\"q\"]\n[13]\n[\"keep\"]\n"
// exit = 0
//
// The rest of the `Vec` shape surface, one mechanism per line: `reverse` (the two
// ends walked towards each other), `swap_remove` (the last element into the hole,
// then the slot taken out), `split_off` (each element moved into the answer
// once) and `retain_mut` (the compaction walk, with the closure borrowing the
// element mutably).
//
// Each is exercised on an element that copies by reading it and on one that owns
// a buffer. That pair is the point: reversing or splitting a `Vec<String>` moves
// three words per element, so a walk that copied instead of moved would free a
// buffer twice, and one that moved twice would free it once and leave the
// original dangling. `split_off(0)` and `split_off(len)` are the two ends, and the
// empty vector is the loop that never runs.
//
// `retain_mut` over an owning element widens the closure's parameter to a `&mut
// T` the caller must not be able to alias with the vector: the walk hands out one
// element at a time and closes the ones it keeps as it goes, so the length is
// already the survivor count when a later step reads it.
// ---
fn main() {
    let mut numbers = vec![1i64, 2, 3, 4, 5];
    numbers.reverse();
    println!("{:?}", numbers);

    let mut odd = vec![1i64, 2, 3, 4];
    odd.reverse();
    println!("{:?}", odd);

    let mut empty: Vec<i64> = vec![];
    empty.reverse();
    println!("{:?}", empty);

    let mut words: Vec<String> = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    words.reverse();
    println!("{:?}", words);

    let mut taken = vec![10i64, 20, 30];
    let first = taken.swap_remove(0);
    println!("{} {:?}", first, taken);

    let mut owned: Vec<String> = vec!["x".to_string(), "y".to_string(), "z".to_string()];
    let removed = owned.swap_remove(1);
    println!("{} {:?}", removed, owned);

    let mut split = vec![1i64, 2, 3, 4];
    let tail = split.split_off(2);
    println!("{:?} {:?}", split, tail);

    let mut split_all = vec![1i64, 2];
    let everything = split_all.split_off(0);
    println!("{:?} {:?}", split_all, everything);

    let mut split_own: Vec<String> = vec!["p".to_string(), "q".to_string()];
    let tail_own = split_own.split_off(1);
    println!("{:?} {:?}", split_own, tail_own);

    let mut kept = vec![1i64, 2, 3];
    kept.retain_mut(|x| {
        *x += 10;
        *x > 12
    });
    println!("{:?}", kept);

    let mut kept_own: Vec<String> = vec!["keep".to_string(), "go".to_string()];
    kept_own.retain_mut(|s| s.len() > 3);
    println!("{:?}", kept_own);
}
