//! The crate's `.ron` files match `content.sha256`.

#[test]
fn the_ron_files_are_the_recorded_ones() {
    f4x_def::content_hash::assert_unchanged(std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
}
