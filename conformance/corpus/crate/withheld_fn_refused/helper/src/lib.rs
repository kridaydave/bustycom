pub struct My;

pub fn name_of<T>() -> &'static str {
    core::any::type_name::<T>()
}
