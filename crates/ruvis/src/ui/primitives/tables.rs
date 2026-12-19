//! Bounded immutable lookup data shared by paint producers.
use std::vec::Vec;
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Key {
    RawGaussian(u32),
    PairedGaussian(u32),
    RectFalloff(usize),
    IntegratedAlpha(usize),
}
type Tables = VecDeque<(Key, Rc<[f32]>)>;
std::thread_local! {
    static TABLES:RefCell<Tables>=const {RefCell::new(VecDeque::new())};
}
pub(in crate::ui) fn get(key: Key, build: impl FnOnce() -> Vec<f32>) -> Rc<[f32]> {
    if let Some(found) = TABLES.with_borrow_mut(|tables| {
        let i = tables.iter().position(|(k, _)| *k == key)?;
        let item = tables.remove(i)?;
        let values = item.1.clone();
        tables.push_back(item);
        Some(values)
    }) {
        return found;
    }
    let values: Rc<[f32]> = build().into();
    if values.len() <= 4096 {
        TABLES.with_borrow_mut(|tables| {
            if tables.len() >= 32 {
                tables.pop_front();
            }
            tables.push_back((key, values.clone()));
        });
    }
    values
}
pub(in crate::ui) fn gaussian(sigma: f32) -> Rc<[f32]> {
    get(Key::RawGaussian(sigma.to_bits()), || {
        let radius = (3. * sigma).ceil() as i32;
        (-radius..=radius)
            .map(|x| (-0.5 * (x as f32 / sigma).powi(2)).exp())
            .collect()
    })
}
pub(in crate::ui) fn phase(t: f32) -> f32 {
    (t * 256.).round_ties_even() / 256.
}

const fn thresholds() -> [f32; 64] {
    let mut table = [0.; 64];
    let mut n = 0;
    while n < 64 {
        table[n] = (((2 * n + 1) * 255 + 64) / 128) as f32 / 255.;
        n += 1;
    }
    table
}
pub(super) const DITHER: [f32; 64] = thresholds();

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_tables() {
        for (n, &t) in DITHER.iter().enumerate() {
            assert_eq!(t, (((n as f32 + 0.5) / 64.) * 255.).round() / 255.);
        }
        let a = gaussian(2.);
        assert!(Rc::ptr_eq(&a, &gaussian(2.)));
        assert!(!Rc::ptr_eq(&a, &gaussian(2.01)));
        for i in 1..40 {
            gaussian(i as f32);
        }
        assert!(!Rc::ptr_eq(&a, &gaussian(2.)));
    }
}
