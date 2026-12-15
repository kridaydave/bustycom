// kind = "pass"
// stdout = "4 0\n"
// exit = 0
// ---
// The repeat of a **zero-sized** element: `[Marker; 4]` takes the `ArrayRepeat`
// path, whose loop body stores the element, so it is the branch the one-byte
// `zst_array_repeat_copy` control never reaches. The array occupies no bytes and
// the length is the one its type carries.
#[derive(Clone, Copy)]
struct Marker;

fn main() {
    let values = [Marker; 4];
    println!("{} {}", values.len(), std::mem::size_of::<[Marker; 4]>());
}
