// kind = "pass"
// stdout = "[1, 2, 3] 3\n[104, 101, 108, 108, 111]\n3 3\n0\n[9]\n"
// exit = 0
// ---
// `to_vec`: the one copy in this family. A block of its own, the length, and a
// capacity equal to it — so `push` past the copy reallocates rather than writing
// into the source's block. The empty case is the vector `Vec::new` makes, with no
// block to free, and `str::as_bytes().to_vec()` is the idiom a parser writes.
fn twice(s: &[i64]) -> Vec<i64> {
    let copy = s.to_vec();
    copy
}

fn main() {
    let nums = [1i64, 2, 3];
    let copy = nums.to_vec();
    println!("{:?} {}", copy, copy.len());
    let text = "hello";
    let bytes: Vec<u8> = text.as_bytes().to_vec();
    println!("{:?}", bytes);
    let from_fn = twice(nums.as_slice());
    println!("{} {}", from_fn.len(), from_fn[2]);
    let empty: Vec<i64> = Vec::new();
    let nothing = empty.as_slice().to_vec();
    println!("{}", nothing.len());
    let owned = vec![9i64];
    println!("{:?}", owned.to_vec());
}
