// kind = "pass"
// stdout = "3 true\n"
// exit = 0
//
// `Option<&T>::take()` on a `&mut Option<&T>` (syn's `mutability.take()`):
// returns the payload and leaves `None`, through `core::mem::replace` on the
// niche'd option-of-address shape. This build had no `take` for `OptRef`.
// ---
fn take_ref<'a>(x: &mut Option<&'a u8>) -> Option<&'a u8> { x.take() }
fn main() { let n = 3u8; let mut o = Some(&n); let v = take_ref(&mut o); println!("{} {}", v.unwrap(), o.is_none()); }
