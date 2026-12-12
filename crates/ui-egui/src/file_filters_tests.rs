//! File pickers offer videos where they take them, findable in the picker's own list.

use crate::{FileKind, file_filters, file_kind};

#[test]
fn a_picker_taking_pictures_and_videos_offers_videos_apart_and_early() {
    let mut exts: Vec<&str> = crate::colorpicker::IMAGE_FILES.to_vec();
    exts.extend(figcraft_format::raw::openable_extensions());
    exts.extend(figcraft_format::video::EXTENSIONS);
    let filters = file_filters(&exts);

    let (_, all) = &filters[0];
    assert_eq!(all.len(), exts.len(), "the first filter takes every file the picker does");
    let first_video = all.iter().position(|e| file_kind(e) == FileKind::Video).unwrap();
    let first_raw = all.iter().position(|e| figcraft_format::raw::openable_extensions().contains(&e.as_str()));
    assert!(first_raw.is_none_or(|r| first_video < r), "videos come before camera raw formats: {all:?}");
    let videos: Vec<_> = filters.iter().filter(|(_, e)| e.iter().all(|x| file_kind(x) == FileKind::Video)).collect();
    assert_eq!(videos.len(), 1, "one filter of videos alone: {filters:?}");

    let pictures_only = file_filters(&crate::colorpicker::IMAGE_FILES);
    assert_eq!(pictures_only.len(), 1, "a picker of pictures alone keeps one filter");
}
