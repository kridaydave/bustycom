// kind = "pass"
// stdout = "int-array true true true\nmixed-tuple true true true\ntext-tuple true true true\nbool-tuple true true true\nfloat-equal false false true\nfloat-order true true true\ndeep-tuple true true true\n"
// exit = 0
//
// Every comparison here is over a *total* order — integers, `char`, `bool`, text,
// and tuples and arrays of them — where the four operators must agree with each
// other: `a < b`, `b > a` and `!(a >= b)` are three spellings of one fact and all
// print `true` together. Each line prints exactly those three.
//
// The last three lines are the ones a fix for the partial-order shape could break:
// two equal float arrays answer `false` to `<` and `>` and `true` to `<=`; a
// decided float pair answers all three `true`; and the nested tuple recurses. Every
// row here passes before the partial-order fix as well, which is what makes it a
// guard rather than a second copy of the defect.
// ---
fn main() {
    let a = [1i32, 2, 3];
    let b = [1i32, 3, 0];
    println!("int-array {} {} {}", a < b, b > a, !(a >= b));
    let x = (1u8, 'b');
    let y = (1u8, 'c');
    println!("mixed-tuple {} {} {}", x < y, y > x, !(x >= y));
    let t = ("ab", 2i64);
    let u = ("abc", 1i64);
    println!("text-tuple {} {} {}", t < u, u > t, !(t >= u));
    let p = (true, -5i8);
    let q = (true, 5i8);
    println!("bool-tuple {} {} {}", p < q, q > p, !(p >= q));
    let e = [0.0f64, 0.0];
    let f = [0.0f64, 0.0];
    println!("float-equal {} {} {}", e < f, e > f, e <= f);
    println!("float-order {} {} {}", 1.5f64 < 2.5, 2.5f64 > 1.5, !(1.5f64 >= 2.5));
    let g = (1i32, (2i32, 3i32));
    let h = (1i32, (2i32, 4i32));
    println!("deep-tuple {} {} {}", g < h, h > g, !(g >= h));
}
