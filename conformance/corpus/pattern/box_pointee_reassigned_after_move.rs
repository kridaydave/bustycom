// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// moving a box's pointee out in an if-let match and assigning `*box = ...`
// in the matching arm reinitializes the box so it can be returned
// ---
enum Type {
    Path(i32),
}
fn fix(mut group: Box<Type>) -> Type {
    if let Type::Path(mut n) = *group {
        if n == 0 {
            return Type::Path(n);
        } else {
            *group = Type::Path(n + 1);
        }
    }
    *group
}
fn main() {
    let b = Box::new(Type::Path(6));
    match fix(b) {
        Type::Path(n) => println!("{}", n),
        Type::Path(_) => println!("0"),
    }
}
