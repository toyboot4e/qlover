//! Updates of the GUI from GitHub Releases.

mod releases;

use std::{env, io, sync::Arc};

use qlover_gui::{InstallRelease, RESTARTED, Release, Updater};
use releases::{Place, PlaceError, Releases};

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
    Ok(found.map(|release| Release {
        version: release.version.to_string(),
        page: release.page.clone(),
        install: installer(place.clone(), releases, release),
    }))
}

/// Returns what installs a release in a place, or why the program cannot be replaced.
fn installer(
    place: Arc<Result<Place, PlaceError>>,
    releases: Releases,
    release: releases::Release,
) -> Result<InstallRelease, String> {
    let place = place
        .as_ref()
        .as_ref()
        .map_err(ToString::to_string)?
        .clone();
    place.check().map_err(|e| e.to_string())?;
    Ok(Arc::new(move |progress| {
        Ok(releases.install(&release, &place, progress)?)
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
