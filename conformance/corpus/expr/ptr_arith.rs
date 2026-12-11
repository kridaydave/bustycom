// kind = "pass"
// stdout = "97\n97\n98\n97\n2\n1\n90\n"
// exit = 0
//
// see compiler/corpus/src/bin/ptr_arith.rs for the same program
// ---
use std::ptr;
pub fn main() {
    let mut buf = [0u8; 8];
    unsafe {
        ptr::copy_nonoverlapping(b"abcd".as_ptr(), buf.as_mut_ptr(), 4);
        println!("{}", buf[0]);
        ptr::copy(buf.as_ptr().add(0), buf.as_mut_ptr().add(1), 3);
        println!("{}", buf[1]);
        println!("{}", buf[2]);
        ptr::copy(buf.as_ptr().add(1), buf.as_mut_ptr().add(0), 3);
        println!("{}", buf[0]);
        let base = buf.as_ptr();
        println!("{}", base.offset(2) as usize - base as usize);
        println!("{}", buf.as_ptr().add(1) as usize - buf.as_ptr() as usize);
        let m = buf.as_mut_ptr();
        *m.sub(0) = b'Z';
        println!("{}", buf[0]);
    }
}
