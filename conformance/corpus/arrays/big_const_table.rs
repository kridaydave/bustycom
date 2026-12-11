// kind = "pass"
// stdout = "11259905140318507392\n4268283376879901652\n479\n"
// exit = 0
// ---
// A crate-scale constant table: enough literal elements that the array is
// packed before parsing and copied as bytes at codegen, which is how a real
// lookup table (ryu's split tables, unicode-ident's tries) reaches this
// compiler. The checksums pin every element, including the widest pair.
static BYTES: [u8; 100] = [0,37,74,111,148,185,222,3,40,77,114,151,188,225,6,43,80,117,154,191,228,9,46,83,120,157,194,231,12,49,86,123,160,197,234,15,52,89,126,163,200,237,18,55,92,129,166,203,240,21,58,95,132,169,206,243,24,61,98,135,172,209,246,27,64,101,138,175,212,249,30,67,104,141,178,215,252,33,70,107,144,181,218,255,36,73,110,147,184,221,2,39,76,113,150,187,224,5,42,79];
static PAIRS: [(u64, u64); 20] = [(1,2),(18446744073709551615,3),(5,6),(7,8),(9,10),(11,12),(13,14),(15,16),(17,18),(19,20),(21,22),(23,24),(25,26),(27,28),(29,30),(31,32),(33,34),(35,9223372036854775807),(100,200),(300,400)];
struct Wrap([u8; 24]);
static WRAPPED: Wrap = Wrap([200,201,202,203,204,205,206,207,208,209,210,211,212,213,214,215,216,217,218,219,220,221,222,223]);
fn main() {
    let mut s: u64 = 0;
    for i in 0..100usize { s = s.wrapping_mul(1000003).wrapping_add(BYTES[i] as u64); }
    for i in 0..20usize { s = s.wrapping_mul(1000003).wrapping_add(PAIRS[i].0.wrapping_add(PAIRS[i].1)); }
    println!("{}", s);
    let mut w: u64 = 0;
    for i in 0..24usize { w = w.wrapping_mul(257).wrapping_add(WRAPPED.0[i] as u64); }
    println!("{}", w);
    println!("{}", BYTES[99] as u64 + PAIRS[19].1);
}
