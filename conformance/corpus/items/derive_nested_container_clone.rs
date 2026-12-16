// kind = "pass"
// stdout = "1 2 2\n3\n2\n1\n2\n"
// exit = 0
//
// `#[derive(Clone)]` over a vector whose element is a vector. The walk refused
// this by name — "this build walks one container at a time" — because an element
// that is a container was thought to be copied as its three words out of the
// temporary the walk built, leaving two owners of one buffer. Measured on this
// walk rather than assumed: the element's own clone collects into a value of its
// own, so the copy owns fresh buffers at every depth and the two frees are two
// distinct blocks (valgrind reports nothing on this program, and on the
// 100-row `Vec<Vec<u32>>` the old comment was written against).
//
// Each line is a different depth or position: the outer vector grew on the clone
// only (1 against 2, the original's text vector still 2), the clone's own text
// vector at 3 rows, a row read back by reference, an array's slot, and a
// three-deep `Vec<Vec<Vec<u8>>>`. The last number is the middle vector's length,
// which only a walk that stepped in twice can answer.
// ---
#[derive(Clone)]
struct Rows {
    text: Vec<Vec<String>>,
    nums: Vec<Vec<i64>>,
    slots: [Vec<u8>; 2],
    deep: Vec<Vec<Vec<u8>>>,
}

fn main() {
    let mut text: Vec<Vec<String>> = Vec::new();
    text.push(vec![String::from("a"), String::from("bb")]);
    text.push(Vec::new());
    let mut nums: Vec<Vec<i64>> = Vec::new();
    nums.push(vec![1i64, 2, 3]);
    let mut deep: Vec<Vec<Vec<u8>>> = Vec::new();
    deep.push(vec![vec![7u8], vec![8u8, 9]]);
    let rows = Rows { text: text, nums: nums, slots: [vec![4u8], Vec::new()], deep: deep };
    let mut copy = rows.clone();
    copy.nums.push(vec![5i64]);
    copy.text.push(vec![String::from("c")]);
    println!("{} {} {}", rows.nums.len(), copy.nums.len(), rows.text.len());
    println!("{}", copy.text.len());
    let first = &copy.text[0];
    println!("{}", first.len());
    let slot = &copy.slots[0];
    println!("{}", slot.len());
    let mid = &copy.deep[0];
    println!("{}", mid.len());
}
