// The three-link chain `serde_json` reaches through `use serde::forward_to_deserialize_any;`:
// one exported macro invoking a second by bare name, which invokes a third, and
// the innermost one writes items. Each link is `local_inner_macros`, so a bare
// name inside a transcriber is this crate's own macro however the caller spells
// the first one.
pub mod chain {
    #[macro_export(local_inner_macros)]
    macro_rules! forward_methods {
        ($($name:ident)*) => {
            $( forward_method_helper!{ $name } )*
        };
    }

    #[macro_export(local_inner_macros)]
    macro_rules! forward_method_helper {
        ($name:ident) => {
            forward_method_body!{ $name }
        };
    }

    #[macro_export]
    macro_rules! forward_method_body {
        ($name:ident) => {
            #[inline]
            fn $name(&self) -> u32 {
                self.0 + $crate::one()
            }
        };
    }
}

pub fn one() -> u32 {
    1
}
