// kind = "pass"
// stdout = "ok\n"
// exit = 0
// ---
//
// `Map<Iter<T>, fn(&T) -> &U>` has a reference item. `next()` must answer the
// niche `Option<&U>` (`OptRef`), not a tagged `Option` holding an `ElemTy::Ref`.
// clap_builder's `RawOccurrenceValues` is this shape.
static N: i32 = 5;
fn f(_: &i32) -> &'static i32 {
    &N
}
struct W<'a> {
    iter: std::iter::Map<std::slice::Iter<'a, i32>, fn(&i32) -> &'static i32>,
}
impl<'a> W<'a> {
    fn first(&mut self) -> Option<&'static i32> {
        self.iter.next()
    }
}
fn main() {
    println!("ok");
}
