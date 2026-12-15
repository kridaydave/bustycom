// kind = "pass"
// stdout = "None\ntrue\nCompact\n"
// exit = 0
//
// `#[derive(Default)]` on an enum answers with the variant `#[default]` marks,
// and the mark is read wherever it sits in the list — csv's `Trim` marks its
// second variant and `csv_core`'s `QuoteStyle` its second as well. The mark is a
// derive helper attribute on the *variant*: nothing else on the variant changes,
// so the neighbours are still ordinary variants and a payload variant beside the
// marked one is still an ordinary payload variant.
// ---
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Trim {
    Headers,
    #[default]
    None,
    Fields,
}

#[derive(Debug, Default, PartialEq)]
enum Style {
    #[default]
    Compact,
    Expanded(u8),
}

fn main() {
    println!("{:?}", Trim::default());
    println!("{}", Trim::default() == Trim::None);
    println!("{:?}", Style::default());
}
