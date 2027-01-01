//! The contents of objects that are kept as they are in the file.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// Bytes that copies share until one of them is changed.
///
/// A photograph can take many megabytes, and undo, the clipboard and the check for changes all
/// keep copies of objects. Comparing copies that are still shared takes no time either.
///
/// Anything that borrows this as `&mut` makes a copy if it is shared, so look before changing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Payload(Arc<Vec<u8>>);

impl From<Vec<u8>> for Payload {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }
}

impl FromIterator<u8> for Payload {
    fn from_iter<I: IntoIterator<Item = u8>>(bytes: I) -> Self {
        Vec::from_iter(bytes).into()
    }
}

impl Deref for Payload {
    type Target = Vec<u8>;

    fn deref(&self) -> &Vec<u8> {
        &self.0
    }
}

impl DerefMut for Payload {
    fn deref_mut(&mut self) -> &mut Vec<u8> {
        Arc::make_mut(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawfile::{DrawBBox, DrawObject};
    use crate::object_type::JPEG;
    use crate::transform::{NoFonts, translate_object, update_bbox};

    #[test]
    fn copies_are_shared_until_one_changes() {
        let first = Payload::from(vec![1, 2, 3]);
        let mut second = first.clone();
        assert!(Arc::ptr_eq(&first.0, &second.0));
        second[0] = 9;
        assert_eq!((&first[..], &second[..]), (&[1, 2, 3][..], &[9, 2, 3][..]));
    }

    #[test]
    fn measuring_an_object_again_does_not_copy_it() {
        let bbox = DrawBBox {
            x0: 0,
            y0: 0,
            x1: 640,
            y1: 1280,
        };
        // The box, the size and resolution, a matrix of 1, and the length.
        let words = [
            0,
            0,
            640,
            1280,
            640,
            1280,
            90,
            90,
            1 << 16,
            0,
            0,
            1 << 16,
            0,
            0,
            0,
        ];
        let payload: Payload = words.into_iter().flat_map(i32::to_le_bytes).collect();
        let mut object = DrawObject::Raw {
            object_type: JPEG,
            bbox: Some(bbox),
            payload: payload.clone(),
        };
        let shared = |object: &DrawObject| match object {
            DrawObject::Raw { payload: now, .. } => Arc::ptr_eq(&now.0, &payload.0),
            _ => false,
        };
        update_bbox(&mut object, &NoFonts);
        assert!(shared(&object));
        translate_object(&mut object, (1, 1));
        assert!(!shared(&object));
    }
}
