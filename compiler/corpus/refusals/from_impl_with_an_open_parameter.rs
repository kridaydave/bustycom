// `S::from(t)` where `t` is the body's own open parameter and every impl of the
// conversion names its input: rustc's `E0277`, `S: From<T>` is not satisfied, at
// the call. Accepted before this unit — the unsettled argument fell to whichever
// impl it could be made to fit, which no corpus case could see.
//
// Refused here and in `conformance/corpus/errors/from_impl_with_an_open_parameter.rs`;
// the `where S: From<T>` spelling stays accepted, because that clause is the promise.
struct S;
impl From<u8> for S { fn from(_: u8) -> S { S } }
impl From<u16> for S { fn from(_: u16) -> S { S } }
fn pick<T>(t: T) -> S { S::from(t) }
fn main() { pick(1u8); }
