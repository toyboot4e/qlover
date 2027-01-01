//! Updates of the GUI from GitHub Releases.

use std::{env, io, sync::Arc};

use qlover_gui::{RESTARTED, Release, Updater};
use qlover_update::{Place, PlaceError, Releases};

/// Returns what replaces this program with new releases.
pub(crate) fn updater() -> Updater {
    // Linux tells another path once the file is replaced.
    let place = Arc::new(Place::of_program());
    if let Ok(place) = &*place {
        place.clean();
    }
    let old = place.clone();
    Updater {
        find: Arc::new(move || find(&place)),
        restart: Box::new(move || restart(&old)),
    }
}

/// Looks for a release that is newer than this program, to install it in a place.
fn find(place: &Arc<Result<Place, PlaceError>>) -> anyhow::Result<Option<Release>> {
    let releases = Releases::of_qlover();
    let found = releases.newer_than(env!("CARGO_PKG_VERSION"))?;
    let place = place.clone();
    Ok(found.map(|release| Release {
        version: release.version.to_string(),
        page: release.page.clone(),
        install: Arc::new(move |progress| {
            let place = place.as_ref().as_ref();
            let place = place.map_err(|e| anyhow::anyhow!("{e}"))?;
            Ok(releases.install(&release, place, progress)?)
        }),
    }))
}

/// Starts the program that took the place of this one.
fn restart(place: &Result<Place, PlaceError>) -> io::Result<()> {
    let place = place
        .as_ref()
        .map_err(|e| io::Error::other(e.to_string()))?;
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    place.start(&args, RESTARTED)
}
