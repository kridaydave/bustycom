// kind = "pass"
// stdout = "false false true false\nfalse true false\ntrue false\ntrue false\ntrue false\ntrue false\ntrue false false\ntrue false\ntrue true false\n"
// exit = 0
//
// A slice's order is its elements' order, at every width and both signs: `&[u16]`,
// `&[u32]`, `&[u64]`, `&[usize]`, `&[i8]`, `&[i32]`, `&[i64]`, `&[char]` and
// `&[f64]`, with equality and the four operators. rustc's `Ord for [A]` is
// lexicographic — the first element that differs decides, and a run that ends first
// is the lesser — and `PartialEq for [A]` is element by element, which is not the
// same question as "are these `len` bytes equal".
//
// The pairs are picked to fail a byte walk three ways. `[3u32]` against `[2u32]` is
// `03 00 00 00` against `02 00 00 00`, which any `memcmp` gets right by luck on the
// first byte; `[256u16]` against `[2u16]` is `00 01` against `02 00`, which
// little-endian `memcmp` calls *less* where rustc says greater. `-1i8` is the byte
// `255`, so a signed element ordered by its bytes reads as the largest and not the
// smallest. And the two-element runs differ only in the *second* element, which is
// past the `len` bytes a byte count of one per element would read.
//
// The lines that answer `false` matter as much as the ones that answer `true`: the
// kernel this pins is `busty_elem_cmp`, the same one `Vec::cmp`, `Vec`'s operators
// and the sorted table's keys read, so a slice that agreed with itself and with
// nothing else would still be a defect here.
// ---
fn main() {
    let a: &[u32] = &[3, 1];
    let b: &[u32] = &[2, 9];
    println!("{} {} {} {}", a == b, a < b, a > b, a <= b);
    let c: &[u16] = &[256];
    let d: &[u16] = &[2];
    println!("{} {} {}", c < d, d < c, c == d);
    let e: &[u64] = &[1, 2];
    let f: &[u64] = &[1, 3];
    println!("{} {}", e < f, f < e);
    let g: &[i8] = &[-1];
    let h: &[i8] = &[1];
    println!("{} {}", g < h, h < g);
    let i: &[i32] = &[-5, 0];
    let j: &[i32] = &[-5, 1];
    println!("{} {}", i < j, j <= i);
    let k: &[i64] = &[-4294967296];
    let l: &[i64] = &[1];
    println!("{} {}", k < l, l < k);
    let m: &[char] = &['a'];
    let n: &[char] = &['\u{161}'];
    println!("{} {} {}", m < n, n < m, m == n);
    let o: &[f64] = &[1.5, -2.0];
    let p: &[f64] = &[1.5, -1.0];
    println!("{} {}", o < p, p < o);
    let q: &[usize] = &[1, 2];
    let r: &[usize] = &[1, 2, 0];
    println!("{} {} {}", q < r, r > q, q == r);
}
