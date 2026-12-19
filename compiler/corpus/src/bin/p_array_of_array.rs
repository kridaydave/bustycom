// An array whose element is an array. This refused — BUSTY002, "an array of
// `[i32; 2]`", because `Ty` carried its element without indirection, so a nested
// array row was a shape this build did not lay out. A fixed array is an element
// row now (`ElemTy::Array`, interned like a vector's), so the construct is a
// program whose output the differential test pins against rustc: the element
// read, the whole row read at each index, an empty nest, and a nest of `&str`.
fn main() {
    let m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    println!("{}", m[0][1]);
    let mut total = 0;
    let mut i = 0;
    while i < 2 {
        total = total + m[i][0] + m[i][1];
        i = i + 1;
    }
    println!("{}", total);
    let empty: [[i32; 2]; 0] = [];
    println!("{}", empty.len());
    let names: [[&str; 1]; 2] = [["a"], ["b"]];
    println!("{} {}", names[0][0], names[1][0]);
    let repeated: [[u8; 3]; 2] = [[7; 3]; 2];
    println!("{} {}", repeated[1][2], repeated.len());
}
