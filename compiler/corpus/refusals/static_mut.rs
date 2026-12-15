static mut COUNTER: u8 = 0;

// Under edition 2024 a `static mut` is reached under `unsafe`, and a *reference*
// to one is the `static_mut_refs` lint — so the fixture copies the value out
// rather than handing `println!` a borrow. The refusal this row asserts is at the
// declaration, which is why neither shape changes it.
fn main() {
    unsafe {
        COUNTER = 1;
    }
    let counter = unsafe { COUNTER };
    println!("{}", counter);
}
