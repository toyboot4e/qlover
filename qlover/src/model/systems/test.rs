//! Systems of the tests, in `testdata/plugins/test`.

use std::sync::LazyLock;

use crate::model::systems::data::DataSystem;

/// `system.toml` of [`english`].
pub(crate) const ENGLISH_TOML: &str =
    include_str!("../../../testdata/plugins/test/english/system.toml");

/// `system.toml` of [`other`].
const OTHER_TOML: &str = include_str!("../../../testdata/plugins/test/other/system.toml");

/// `system.toml` of [`affixes`].
const AFFIXES_TOML: &str = include_str!("../../../testdata/plugins/test/affixes/system.toml");

/// [`ENGLISH_TOML`] read once, as compiling its orthography rules takes a while.
static ENGLISH: LazyLock<DataSystem> =
    LazyLock::new(|| DataSystem::from_toml(ENGLISH_TOML).unwrap());

/// Returns the default system of the tests, with the keys of a steno machine.
pub(crate) fn english() -> DataSystem {
    ENGLISH.clone()
}

/// Returns a system whose upper left key presses the number key.
pub(crate) fn other() -> DataSystem {
    DataSystem::from_toml(OTHER_TOML).unwrap()
}

/// Returns a system with keys of its own, some of which add affixes.
pub(crate) fn affixes() -> DataSystem {
    DataSystem::from_toml(AFFIXES_TOML).unwrap()
}
