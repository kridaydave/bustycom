// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0658"]
//
// A `match` whose scrutinee is a string. rustc refuses the program — `E0658:
// cannot match on `str` in statics` — so there is no value to fold and none to
// print.
//
// This case is the wrong-acceptance direction, and it caught one: the evaluator
// compared two byte strings happily and printed `1` where rustc refuses. A shape
// the evaluator does not model is a refusal now, never a fold, because the
// confident answer is the only outcome worse than a refusal.
//
// The codes diverge and the divergence is the record: both compilers reject the
// program, busty naming the shape it does not fold and rustc naming the language
// rule. Emitting `E0658` from the evaluator would close it.
// ---
static S: u32 = match "hi" { "hi" => 1, _ => 0 };

fn main() {
    println!("{}", S);
}
