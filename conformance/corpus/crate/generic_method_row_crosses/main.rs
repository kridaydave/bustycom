// kind = "pass"
// stdout = "7 9 3\n"
// exit = 0
//
// A method that declares its **own** type parameter, called across a crate
// boundary. The image carries the method's parameter list, so the dependent can
// write the call at all, and the body crosses in the dependency's side file under
// `<Self>::<name>` — the same substitution a free generic function already takes,
// one position wider.
//
// Three shapes in one program, because they fail for three different reasons:
// `keep` is an inherent method, `tagged` is a trait method of a trait the
// dependency declares and implements, and `bump` is the non-generic neighbour that
// must keep building. Before this row existed none of them crossed: `publish_methods`
// and `withhold_trait_method` skipped every method with a non-empty parameter list
// ("this image carries no generics"), so the dependent got
// `BUSTY002: ... this build's metadata carries no row for its methods`.
// ---
use helper::Tagged;

fn main() {
    let mut tag = helper::Tag(1);
    tag.bump(2);
    println!("{} {} {}", tag.keep(7u64), tag.tagged(9u64), tag.plain());
}
