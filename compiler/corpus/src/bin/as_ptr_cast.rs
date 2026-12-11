// `as_mut_ptr().cast::<[T; N]>()`: the array's address renamed to its buffer
// type, written through `&mut *ptr` the way a formatting buffer is filled.
pub fn main() {
    let mut arr = [0u8; 3];
    let p = arr.as_mut_ptr().cast::<[u8; 3]>();
    unsafe {
        (*p)[1] = 66;
    }
    println!("{}", arr[1]);
    println!("{}", arr.as_ptr() == arr.as_ptr());
}
