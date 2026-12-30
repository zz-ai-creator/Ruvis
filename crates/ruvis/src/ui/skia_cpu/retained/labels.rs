//! An immutable label is relative to its origin. If a batch moves text
//! between nodes, reuse that Skia blob before asking Paragraph to shape it.
//! Only borrow from the last committed list, never from partially staged edits.
use super::*;
use std::collections::HashMap;

#[derive(PartialEq, Eq, Hash)]
struct Geometry<'a> {
    text: &'a str,
    size: u32,
    weight: u16,
    scale: u32,
    phase: [u32; 2],
    lcd: bool,
}

impl<'a> Geometry<'a> {
    fn of(key: &'a Key) -> Option<Self> {
        let Visual::Text(text, size, weight, ink) = &key.visual else {
            return None;
        };
        let t = key.text.as_ref()?;
        // Only default, unbounded labels. Inline flow, decorations and
        // transforms already leave the simple recording path in compile().
        if text.len() > 256
            || !t.runs.is_empty()
            || t.ty.is_some()
            || t.style != TextStyle::default()
        {
            return None;
        }
        Some(Self {
            text,
            size: size.to_bits(),
            weight: *weight,
            scale: key.scale.to_bits(),
            phase: t.offset.map(f32::to_bits),
            lcd: key.lcd && paint::alpha(*ink) == 255,
        })
    }
}

pub(super) struct PreviousLabels<'a> {
    list: &'a [Command],
    skip: usize,
    index: Option<HashMap<Geometry<'a>, (&'a strikes::Strike, usize)>>,
}

impl<'a> PreviousLabels<'a> {
    pub(super) fn new(list: &'a [Command], enabled: bool, edits: usize) -> Self {
        Self {
            list: if enabled { list } else { &[] },
            // Bound the cost of indexing a large list on sparse edits.
            skip: if edits >= 32 && edits >= list.len() / 8 {
                0
            } else {
                (list.len() / 128).max(4)
            },
            index: None,
        }
    }

    pub(super) fn find(&mut self, key: &Key) -> Option<(strikes::Strike, usize)> {
        if self.list.is_empty() {
            return None;
        }
        let geometry = Geometry::of(key)?;
        if self.skip > 0 {
            self.skip -= 1;
            return None;
        }
        let index = self.index.get_or_insert_with(|| {
            let mut index = HashMap::with_capacity(self.list.len() / 2);
            for op in self.list {
                if let Recording::Label(blob, count) = &op.recording
                    && let Some(old) = Geometry::of(&op.key)
                {
                    index.insert(old, (blob, *count));
                }
            }
            index
        });
        let &(blob, count) = index.get(&geometry)?;
        Some((blob.clone(), count))
    }
}
