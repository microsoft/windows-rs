pub(crate) fn step(
    current: Option<usize>,
    len: usize,
    reverse: bool,
    mut eligible: impl FnMut(usize) -> bool,
) -> Option<usize> {
    if reverse {
        let end = current.unwrap_or(len);
        (0..end)
            .rev()
            .chain((end..len).rev())
            .find(|&i| eligible(i))
    } else {
        let start = current.map_or(0, |i| i + 1);
        (start..len).chain(0..start).find(|&i| eligible(i))
    }
}
