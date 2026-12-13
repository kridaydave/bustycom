// A placeholder's spec, which was the refusal `refusals/format_spec.rs` until the
// twelve-word record reached the runtime leaf that prints at it: the radix, the
// width and the zero padding of `{:x}` and `{:#06x}`, and the plain form beside
// them, so the bytes the refusal used to name are the bytes a program now prints.
fn main() {
    println!("{:x} {:#06x}", 255, 255);
    println!("{:>6}|{:*<6}|{:^7}|", 42, 42, 42);
}
