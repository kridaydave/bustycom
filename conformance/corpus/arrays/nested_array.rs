// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// An array whose element is an array. The refusal this file carried ("this
// compiler's array element is carried without indirection, so the shape is
// refused by name") no longer holds: a fixed array is an element row
// (`ElemTy::Array`) with its own width, so the shape is a value and its element
// reads at `[0][1]`. Promoted in place, as every case is.
// ---
fn main() {
    let m: [[i32; 2]; 2] = [[1, 2], [3, 4]];
    println!("{}", m[0][1]);
}
