#[repr(C)]
pub(crate) struct Slots<T = i64> {
    data: *const T,
    count: i64,
    capacity: i64,
}

impl<T> Slots<T> {
    pub(crate) fn view(values: &[T]) -> Self {
        Self { data: values.as_ptr(), count: values.len() as i64, capacity: 0 }
    }
}

impl Slots {
    pub(super) fn indices(&self) -> Vec<usize> {
        if self.count == 0 { return Vec::new(); }
        let values = unsafe { std::slice::from_raw_parts(self.data, self.count as usize) };
        values.iter().map(|&at| at as usize).collect()
    }
}
