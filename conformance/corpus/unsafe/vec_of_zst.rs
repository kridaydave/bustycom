// kind = "pass"
// stdout = "3 24 2 3 4 4\n"
// exit = 0
// ---
// A `Vec<Z>` of a zero-sized element holds no buffer: the length is the count and
// every element address is the buffer's own, because the stride is zero. The
// header is the same three words as any vector's, which the `24` is.
struct Marker;

fn main() {
    let mut values: Vec<Marker> = Vec::new();
    values.push(Marker);
    values.push(Marker);
    values.push(Marker);
    let count = values.len();
    let mut reserved: Vec<Marker> = Vec::with_capacity(64);
    reserved.push(Marker);
    reserved.push(Marker);
    let with_capacity = reserved.len();

    let mut walked = 0;
    for _marker in &values {
        walked += 1;
    }
    values.push(Marker);
    values.push(Marker);
    values.truncate(4);
    let after_truncate = values.len();
    values.clear();
    let mut extended: Vec<Marker> = Vec::new();
    extended.push(Marker);
    extended.extend(values);
    let mut grown: Vec<Marker> = Vec::new();
    grown.push(Marker);
    grown.push(Marker);
    grown.push(Marker);
    extended.extend(grown);
    let after_extend = extended.len();
    println!(
        "{} {} {} {} {} {}",
        count,
        std::mem::size_of::<Vec<Marker>>(),
        with_capacity,
        walked,
        after_truncate,
        after_extend
    );
}
