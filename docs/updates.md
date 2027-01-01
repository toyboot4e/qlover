# Updates

The Qlover of [GitHub Releases](https://github.com/toyboot4e/qlover/releases) looks for a new version as its window starts, and then once a day. It tells of one at the bottom of the window, with a link to what is new. "Update and restart" downloads it, puts it in the place of the old one and starts it. Nothing is downloaded before. "Later" hides it until the next start, and Settings → Application still has it.

To not look for new versions, turn that off in Settings → Application, or in the [configuration](config.md):

```toml
[app]
check_updates = false
```

## Other installations

Something else may have installed Qlover, and has to update it then:

- Qlover that is built from source, as by the flake, Home Manager or `cargo install`, does not look for new versions. It lacks the code for that, unless it is built with the feature `self-update`.
- A package of the download tells of a new version, but leaves the program to the package manager. Qlover knows the folders of Nix, Guix, Homebrew, Scoop, WinGet, Chocolatey, the Microsoft Store, mise, asdf and cargo, and any other folder that it cannot write to.

## What it connects to

Qlover runs the `curl` of the system to read `latest.json` of the latest release from GitHub, without anything about you or your settings. GitHub sees your IP address, as with any download.

`latest.json` has the hash of each download, and is signed by a key that only the release workflow has. Qlover has the public key built in, and refuses anything else. To check a download by hand, compare its SHA-256 hash with that in `latest.json`, after this:

```sh
minisign -V -p qlover-update/release.pub -m latest.json -x latest.json.minisig
```

## If it fails

Qlover stays as it was, and tells why:

- It cannot write to its folder, as in `/usr/local/bin` or `C:\Program Files`. Update it the way you installed it, or move it to a folder of yours.
- On macOS, it still runs from where it was downloaded to. Move `Qlover.app` to the Applications folder with Finder.
- On Linux, `curl` is not installed.
