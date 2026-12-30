//! Physical input crosses the display callback, a versioned target map
//! and sometimes a handset viewer. They all cancel on a broken sequence.
//! Only the target map attaches a binding version to each sample.
use super::{Edge, Point};
use std::collections::VecDeque;

pub const MAX_CONTACTS: usize = 16;

pub fn bounded(point: Point) -> bool {
    point.x.unsigned_abs() <= 8192 && point.y.unsigned_abs() <= 8192
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactSample<B = ()> {
    pub edge: Edge,
    pub point: Point,
    binding: B,
}

impl ContactSample {
    pub fn new(edge: Edge, point: Point) -> Self {
        Self {
            edge,
            point,
            binding: (),
        }
    }
}

impl<B: Copy> ContactSample<B> {
    pub fn binding(&self) -> B {
        self.binding
    }
}

pub struct ContactQueue<B = ()> {
    pending: VecDeque<ContactSample<B>>,
}

impl<B> Default for ContactQueue<B> {
    fn default() -> Self {
        Self {
            pending: VecDeque::with_capacity(MAX_CONTACTS),
        }
    }
}

impl ContactQueue {
    pub fn push(&mut self, edge: Edge, point: Point) -> Option<Edge> {
        self.record(edge, point, ())
    }

    pub fn batch(&mut self) -> &[ContactSample] {
        self.pending.make_contiguous()
    }
}

impl<B: Copy + Eq> ContactQueue<B> {
    /// Return the edge to notify once the caller releases the queue.
    /// Identical adjacent moves cannot cross a new threshold or change a
    /// held key. Never merge different points, including a drag and return.
    pub fn record(&mut self, edge: Edge, point: Point, binding: B) -> Option<Edge> {
        let sample = ContactSample {
            edge,
            point,
            binding,
        };
        if edge == Edge::Move && self.pending.back() == Some(&sample) {
            return None;
        }
        let cancelled = edge == Edge::Lost || !bounded(point);
        if cancelled || self.pending.len() == MAX_CONTACTS {
            self.pending.clear();
            self.pending.push_back(ContactSample {
                edge: Edge::Lost,
                point: Point::default(),
                binding,
            });
            // A new down can begin a complete contact after the cancellation.
            // A move or release from the interrupted gesture cannot.
            if cancelled || edge != Edge::Down {
                return Some(Edge::Lost);
            }
        }
        self.pending.push_back(sample);
        Some(edge)
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn needs_targets(&self) -> bool {
        self.pending.len() > 1 || self.pending.front().is_some_and(|s| s.edge != Edge::Lost)
    }

    pub fn take(&mut self) -> Option<ContactSample<B>> {
        self.pending.pop_front()
    }

    pub fn clear(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> ContactQueue<u64> {
        let mut queue = ContactQueue::default();
        for i in 0..MAX_CONTACTS {
            let edge = if i == 0 { Edge::Down } else { Edge::Move };
            queue.record(
                edge,
                Point {
                    x: i as i32,
                    y: 233,
                },
                5,
            );
        }
        queue
    }

    #[test]
    fn overflow_keeps_only_cancellation_and_a_fresh_press() {
        let mut queue = full();
        let point = Point { x: 233, y: 233 };
        assert_eq!(queue.record(Edge::Down, point, 7), Some(Edge::Down));
        assert!(queue.needs_targets());
        assert_eq!(queue.take().unwrap().edge, Edge::Lost);
        let fresh = queue.take().unwrap();
        assert_eq!(
            (fresh.edge, fresh.point, fresh.binding()),
            (Edge::Down, point, 7)
        );
        assert!(queue.is_empty());
        for edge in [Edge::Move, Edge::Up, Edge::Lost] {
            let mut queue = full();
            assert_eq!(queue.record(edge, point, 5), Some(Edge::Lost));
            assert!(!queue.needs_targets());
            assert_eq!(queue.take().unwrap().edge, Edge::Lost);
            assert!(queue.is_empty());
        }
    }

    #[test]
    fn duplicate_motion_does_not_evict_a_press_or_hide_a_change() {
        let mut queue = full();
        let point = Point {
            x: MAX_CONTACTS as i32 - 1,
            y: 233,
        };
        assert_eq!(queue.record(Edge::Move, point, 5), None);
        assert_eq!(queue.take().unwrap().edge, Edge::Down);
        assert_eq!(queue.record(Edge::Move, point, 6), Some(Edge::Move));
        assert_eq!(
            queue.record(Edge::Down, Point { x: i32::MIN, y: 0 }, 6),
            Some(Edge::Lost)
        );
        assert_eq!(queue.take().unwrap().edge, Edge::Lost);
        assert!(queue.is_empty());
    }
}
