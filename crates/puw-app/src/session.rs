//! What the app knows about the current set of photos. Plain data: `AppCore` locks it only to
//! read a job's inputs and to write its results, never while a job works.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::board::Board;
use crate::photos::{PhotoId, PhotoList};
use crate::{Detail, OutputRule};

/// An area as the editor sent it, at the photo's edit size, not yet confirmed.
#[derive(Debug, Clone)]
pub(crate) struct Draft {
    pub w: u32,
    pub h: u32,
    pub bytes: Vec<u8>,
}

pub(crate) use crate::area::Area;

/// Everything known about one photo.
#[derive(Debug, Default)]
pub(crate) struct PhotoData {
    /// The area the editor sent for a preview, not yet part of any group.
    pub draft: Option<Draft>,
    /// The last preview, JPEG at edit size.
    pub preview: Option<Arc<Vec<u8>>>,
    /// The file the last cleaning run saved for this photo, and how it was made: the area it
    /// removed, where results went and how much detail was kept.
    pub result: Option<PathBuf>,
    pub result_made: Option<Made>,
}

/// How a result was made; a photo is done again when any of it changes.
#[derive(Debug, Clone)]
pub(crate) struct Made {
    pub area: Arc<Area>,
    pub output: OutputRule,
    pub detail: Detail,
}

impl Made {
    /// An area equal by value (the same photo size, bounds and pixels: the board makes a new
    /// area for every run), the same output rule and detail.
    pub fn same(&self, area: &Arc<Area>, output: &OutputRule, detail: Detail) -> bool {
        (Arc::ptr_eq(&self.area, area) || *self.area == **area)
            && self.output == *output
            && self.detail == detail
    }
}

/// A photo waiting for matching: id, file and upright size.
pub(crate) type Unmatched = (PhotoId, PathBuf, (u32, u32));

#[derive(Debug, Default)]
pub(crate) struct Session {
    pub photos: PhotoList,
    /// The groups board: shapes, members, spots, picks and undo.
    pub board: Board,
    pub data: HashMap<PhotoId, PhotoData>,
    /// The folder the person chose for the results of this set, when the usual one cannot
    /// be written.
    pub output_override: Option<PathBuf>,
}

impl Session {
    /// Removes photo `id` from the list, with everything known about it.
    pub fn remove(&mut self, id: PhotoId) {
        self.photos.remove(id);
        self.board.remove_photo(id);
        self.data.remove(&id);
    }

    /// Forgets the photos and everything learned from them. Ids are not reused.
    pub fn clear(&mut self) {
        self.photos.clear();
        self.board.clear();
        self.data.clear();
        self.output_override = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_a_photo_forgets_its_data() {
        let mut s = Session::default();
        s.data.entry(3).or_default().preview = Some(Arc::new(vec![1]));
        s.data.entry(4).or_default().preview = Some(Arc::new(vec![2]));
        s.remove(3);
        assert!(!s.data.contains_key(&3));
        assert!(s.data.contains_key(&4));
    }
}
