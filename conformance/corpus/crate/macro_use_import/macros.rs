macro_rules! escape {
    ($($inner:expr),*) => {
        concat!("[", $($inner),*, "]")
    };
}
