// kind = "pass"
// stdout = "1 1 8 128\nSome(8) Some(16) None\n1 1024\nSome(1)\n"
// exit = 0
//
// `next_power_of_two` and its checked form, which rustc has on the unsigned
// widths only: the smear of the highest set bit, and the `None` it answers where
// the rounding has nowhere to go.
// ---
// `next_power_of_two` and its checked form, which rustc has on the unsigned
// widths only: the smear of the highest set bit, and the `None` it answers where
// the rounding has nowhere to go.
fn main() {
    println!("{} {} {} {}", 0u8.next_power_of_two(), 1u8.next_power_of_two(), 5u8.next_power_of_two(), 128u8.next_power_of_two());
    println!("{:?} {:?} {:?}", 8u32.checked_next_power_of_two(), 9u32.checked_next_power_of_two(), u32::MAX.checked_next_power_of_two());
    println!("{} {}", 1u64.next_power_of_two(), 1000u16.next_power_of_two());
    println!("{:?}", 1u16.checked_next_power_of_two());
}
