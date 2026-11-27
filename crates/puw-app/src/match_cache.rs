//! Photos prepared for matching ([`MatchImage`]), kept so that every drawing and round of a
//! finding matches a photo without reading and reducing it again.
//!
//! `AppCore` keeps one behind a mutex that is held only to look a photo up or to put one in:
//! a photo is read and prepared without it ([`crate::AppCore`]'s `prepared`).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use puw_core::MatchImage;

use crate::photos::PhotoId;

/// Memory the prepared photos may take: about 250 photos (a prepared photo is the
/// luma at long side 1536, about 3 MB).
pub(crate) const MATCH_CACHE_BYTES: usize = 800_000_000;

#[derive(Debug)]
pub(crate) struct MatchCache {
    budget: usize,
    used: usize,
    images: HashMap<PhotoId, Arc<MatchImage>>,
    /// Ids in the order they were put in, oldest first.
    order: VecDeque<PhotoId>,
    /// Photos prepared so far, for tests.
    prepared: usize,
}

impl Default for MatchCache {
    fn default() -> MatchCache {
        MatchCache::new(MATCH_CACHE_BYTES)
    }
}

impl MatchCache {
    pub fn new(budget: usize) -> MatchCache {
        MatchCache {
            budget,
            used: 0,
            images: HashMap::new(),
            order: VecDeque::new(),
            prepared: 0,
        }
    }

    pub fn get(&self, id: PhotoId) -> Option<Arc<MatchImage>> {
        self.images.get(&id).cloned()
    }

    /// Keeps `img` as photo `id` prepared (counted as one preparation) and returns it. The
    /// oldest photos are dropped until the cache fits its budget again, `img` too when it alone
    /// does not fit.
    pub fn insert(&mut self, id: PhotoId, img: MatchImage) -> Arc<MatchImage> {
        self.prepared += 1;
        let img = Arc::new(img);
        self.forget(id);
        self.used += img.heap_bytes();
        self.images.insert(id, img.clone());
        self.order.push_back(id);
        while self.used > self.budget {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(gone) = self.images.remove(&old) {
                self.used -= gone.heap_bytes();
            }
        }
        img
    }

    /// Drops photo `id` (it left the list).
    pub fn forget(&mut self, id: PhotoId) {
        if let Some(gone) = self.images.remove(&id) {
            self.used -= gone.heap_bytes();
            self.order.retain(|&i| i != id);
        }
    }

    /// Drops every photo; the count of preparations stays.
    pub fn clear(&mut self) {
        self.images.clear();
        self.order.clear();
        self.used = 0;
    }

    /// A new budget; photos are dropped, oldest first, until the cache fits it.
    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
        while self.used > self.budget {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(gone) = self.images.remove(&old) {
                self.used -= gone.heap_bytes();
            }
        }
    }

    pub fn prepared(&self) -> usize {
        self.prepared
    }

    #[cfg(test)]
    fn bytes(&self) -> usize {
        self.images.values().map(|i| i.heap_bytes()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(seed: u8) -> MatchImage {
        MatchImage::new(&image::RgbImage::from_pixel(
            300,
            200,
            image::Rgb([seed, 90, 120]),
        ))
    }

    #[test]
    fn match_cache_stays_in_budget() {
        let one = image(0).heap_bytes();
        let mut cache = MatchCache::new(3 * one);
        for id in 0..5 {
            let img = cache.insert(id, image(id as u8));
            assert_eq!(img.native_size(), (300, 200));
            assert!(cache.bytes() <= 3 * one, "{} > {}", cache.bytes(), 3 * one);
        }
        assert!(cache.get(0).is_none() && cache.get(1).is_none());
        assert!((2..5).all(|id| cache.get(id).is_some()));
        assert_eq!(cache.prepared(), 5);
        assert_eq!(cache.used, cache.bytes());

        cache.forget(3);
        assert!(cache.get(3).is_none());
        assert_eq!(cache.used, cache.bytes());
        cache.set_budget(one);
        assert!(cache.get(2).is_none() && cache.get(4).is_some());
        cache.clear();
        assert!(cache.get(4).is_none());
        assert_eq!((cache.used, cache.prepared()), (0, 5));
    }

    #[test]
    fn a_photo_too_large_for_the_budget_is_still_returned() {
        let mut cache = MatchCache::new(10);
        let img = cache.insert(1, image(1));
        assert_eq!(img.native_size(), (300, 200));
        assert!(cache.get(1).is_none());
        assert_eq!(cache.used, 0);
    }
}
