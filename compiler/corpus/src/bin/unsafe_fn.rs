// An `unsafe fn`: raw-pointer operations inside it need no further block,
// and a call to it outside one is refused by the safety gate.
pub unsafe fn read_at(p: *const u8) -> u8 { *p }
pub fn main() {
    let x: u8 = 7;
    let v = unsafe { read_at(&x) };
    println!("{}", v);
}
