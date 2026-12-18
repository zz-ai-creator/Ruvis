#![cfg(feature = "texture")]
use ruvis::texture::*;

fn f(sequence: u64, slot: u8) -> Frame {
    Frame {
        generation: 8,
        sequence,
        slot,
    }
}

#[derive(Default)]
struct Mock {
    calls: Vec<(u64, char)>,
    pending: Option<u8>,
    fail: Option<char>,
    owned: Option<Frame>,
}
impl SyncBackend for Mock {
    fn try_acquire(&mut self, f: Frame) -> Acquire {
        assert!(self.owned.is_none());
        self.calls.push((f.sequence, 'A'));
        if self.fail == Some('A') {
            return Acquire::Failed;
        }
        if self.pending == Some(f.slot) {
            return Acquire::Pending;
        }
        self.owned = Some(f);
        Acquire::Ready
    }
    fn copy_and_flush(&mut self, f: Frame) -> bool {
        assert_eq!(self.owned, Some(f));
        self.calls.push((f.sequence, 'C'));
        self.fail != Some('C')
    }
    fn release(&mut self, f: Frame) -> bool {
        assert_eq!(self.owned.take(), Some(f));
        self.calls.push((f.sequence, 'R'));
        self.fail != Some('R')
    }
}
#[test]
fn replacement_during_wait_and_late_recycling() {
    let mut c = Consumer::new(8, 3);
    let mut m = Mock {
        pending: Some(0),
        ..Default::default()
    };
    c.accept(f(1, 0), true).unwrap();
    assert!(c.poll(&mut m, |_, _| panic!()));
    c.accept(f(3, 2), true).unwrap();
    c.accept(f(2, 1), false).unwrap();
    for slot in 0..3 {
        assert_eq!(c.accept(f(4, slot), true), Err(Reject::Busy));
    }
    let mut done = vec![];
    assert!(c.poll(&mut m, |f, o| done.push((f, o))));
    m.pending = None;
    assert!(!c.poll(&mut m, |f, o| done.push((f, o))));
    assert_eq!(
        done,
        [
            (f(2, 1), Outcome::Superseded),
            (f(3, 2), Outcome::Copied),
            (f(1, 0), Outcome::Superseded)
        ]
    );
    assert_eq!(
        m.calls,
        [
            (1, 'A'),
            (1, 'A'),
            (2, 'A'),
            (2, 'R'),
            (3, 'A'),
            (3, 'C'),
            (3, 'R'),
            (1, 'A'),
            (1, 'R')
        ]
    );
    assert_eq!(
        c.stats(),
        Stats {
            accepted: 3,
            copied: 1,
            superseded: 2,
            ..Default::default()
        }
    );
    assert_eq!(c.accept(f(1, 0), false), Err(Reject::Sequence));
    assert_eq!(c.accept(f(2, 0), true), Err(Reject::Sequence));
    c.accept(f(4, 0), true).unwrap();
    assert!(!c.supersede(f(1, 0)));
    assert!(c.supersede(f(4, 0)));
    assert!(!c.poll(&mut m, |_, o| assert_eq!(o, Outcome::Superseded)));
    assert!(m.calls.ends_with(&[(4, 'A'), (4, 'R')]));
}
#[test]
fn timed_out_recycle_is_retired_once() {
    let mut c = Consumer::new(8, 2);
    let mut m = Mock {
        pending: Some(1),
        ..Default::default()
    };
    c.accept(f(1, 1), true).unwrap();
    assert!(c.poll(&mut m, |_, _| panic!()));
    assert!(c.supersede(f(1, 1)));
    let mut done = vec![];
    assert!(!c.poll(&mut m, |f, o| done.push((f, o))));
    assert!(!c.poll(&mut m, |_, _| panic!()));
    assert_eq!(m.calls, [(1, 'A'), (1, 'A')]);
    assert_eq!(done, [(f(1, 1), Outcome::Retired)]);
    assert_eq!(c.accept(f(2, 1), true), Err(Reject::Retired));
    assert_eq!(
        c.stats(),
        Stats {
            accepted: 1,
            timed_out: 1,
            retired: 1,
            ..Default::default()
        }
    );
    c.close(|_, _| panic!());
}
#[test]
fn failures_never_grant_reuse() {
    for fail in ['A', 'C', 'R'] {
        let mut m = Mock {
            fail: Some(fail),
            ..Default::default()
        };
        let mut c = Consumer::new(8, 3);
        c.accept(f(1, 2), true).unwrap();
        assert!(!c.poll(&mut m, |id, outcome| assert_eq!(
            (id, outcome),
            (f(1, 2), Outcome::Retired)
        )));
        assert_eq!(c.stats().retired, 1);
        assert_eq!(c.stats().copied, 0);
        assert_eq!(c.accept(f(2, 2), true), Err(Reject::Retired));
        assert_eq!(
            m.calls.iter().map(|p| p.1).collect::<String>(),
            if fail == 'A' { "A" } else { "ACR" }
        );
    }
}
#[test]
fn loss_and_recreation() {
    let mut c = Consumer::new(8, 2);
    assert_eq!(c.accept(f(1, 3), true), Err(Reject::InvalidSlot));
    for i in 0..3 {
        c.accept(f(i + 1, i as u8), true).unwrap();
    }
    let mut done = vec![];
    c.close(|f, o| done.push((f, o)));
    c.close(|_, _| panic!());
    assert!(!c.poll(&mut Mock::default(), |_, _| panic!()));
    assert_eq!(
        done,
        [
            (f(1, 0), Outcome::Retired),
            (f(2, 1), Outcome::Retired),
            (f(3, 2), Outcome::Retired)
        ]
    );
    assert_eq!(c.stats().accepted, c.stats().retired);
    assert_eq!(c.accept(f(4, 0), true), Err(Reject::Closed));
    let mut next = Consumer::new(9, 1);
    assert_eq!(next.accept(f(3, 2), true), Err(Reject::Stale));
    next.accept(
        Frame {
            generation: 9,
            ..f(1, 0)
        },
        true,
    )
    .unwrap();
    assert!(!next.poll(&mut Mock::default(), |_, o| assert_eq!(o, Outcome::Copied)));
    assert_eq!(next.stats().accepted, 1);
}
#[test]
fn repeated_handoffs_balance_every_slot() {
    let mut c = Consumer::new(8, 3);
    let mut m = Mock::default();
    let mut done = vec![];
    for i in 0..1000 {
        for slot in 0..3 {
            c.accept(f(i * 3 + slot, slot as u8), true).unwrap();
        }
        m.pending = Some((i % 3) as u8);
        assert!(c.poll(&mut m, |id, o| done.push((id.sequence, o))));
        m.pending = None;
        assert!(!c.poll(&mut m, |id, o| done.push((id.sequence, o))));
    }
    done.sort_by_key(|p| p.0);
    assert_eq!(done.len(), 3000);
    for (i, (sequence, o)) in done.into_iter().enumerate() {
        assert_eq!(sequence, i as u64);
        assert_eq!(
            o,
            if i % 3 == 2 {
                Outcome::Copied
            } else {
                Outcome::Superseded
            }
        );
    }
    assert_eq!(
        c.stats(),
        Stats {
            accepted: 3000,
            copied: 1000,
            superseded: 2000,
            ..Default::default()
        }
    );
}

#[test]
fn hidden_batch_cancels_earlier_visible_copy() {
    let mut c = Consumer::new(8, 3);
    let mut m = Mock {
        pending: Some(2),
        ..Default::default()
    };
    c.accept(f(1, 2), true).unwrap();
    assert!(c.poll(&mut m, |_, _| panic!()));
    c.accept(f(2, 0), false).unwrap();
    m.pending = None;
    assert!(!c.poll(&mut m, |_, o| assert_eq!(o, Outcome::Superseded)));
    assert_eq!(m.calls, [(1, 'A'), (2, 'A'), (2, 'R'), (1, 'A'), (1, 'R')]);
    assert_eq!(c.stats().superseded, 2);
}
