#![cfg(feature = "assets")]

use katex_pure::assets;

#[test]
fn get_finds_every_file() {
    for (path, data) in assets::FILES {
        assert_eq!(assets::get(path), Some(*data));
    }
    assert_eq!(assets::get(""), None);
    assert_eq!(assets::get("fonts/missing.woff2"), None);
}
