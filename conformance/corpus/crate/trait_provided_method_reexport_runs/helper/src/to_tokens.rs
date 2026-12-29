pub trait ToTokens {
    fn to_tokens(&self) -> i32;

    fn into_token_stream(self) -> i32
    where
        Self: Sized,
    {
        self.to_tokens() + 1
    }
}
