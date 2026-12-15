// `#[no_mangle]` decides the symbol a function is linked under, and this build
// names its own: honouring it would be a different ABI contract, and ignoring it
// would link a program whose own export list is not what it wrote.
#[unsafe(no_mangle)]
pub fn exported() -> u8 {
    1
}

fn main() {
    println!("{}", exported());
}
