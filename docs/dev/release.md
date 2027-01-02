# Releasing

## Once, before the first release

1. Run `just release-keys`, with `gh` logged in as an administrator of the repository. It creates the key and the certificate that releases are signed by, and gives them to the environment `release` on GitHub.
2. Back up the folder that it names. Without the keys, users have to update by hand.
3. Commit `qlover-app/release.pub`.

`gh secret list --env release` then shows `MINISIGN_KEY`, `MACOS_CERTIFICATE` and `MACOS_CERTIFICATE_PASSWORD`.

Also set up the [server for feedback](../../feedback/README.md#set-up), which is not part of a release and is deployed by hand.

## Each release

1. If `feedback/` changed since its last deployment, run `just feedback::deploy` with the ID of its database (in `feedback/cloudflare.config.ts`). Released versions of Qlover go on sending to it, so it has to keep its URL and take what they send.
2. Run `just release 0.2.0` on `main`, without uncommitted changes. It sets the version, commits and tags it.
3. Run `git push origin main v0.2.0`. The tag starts the [release workflow](../../.github/workflows/release.yml).
4. Approve its two jobs that use the keys, first to sign and then to draft the release.
5. Check the notes and the files of the draft, then publish it as the latest release. Qlover now offers it to users.
6. Approve the [crates workflow](../../.github/workflows/crates.yml), which publishing the draft starts. A version on crates.io cannot be replaced, only yanked.
7. Run `just website::deploy`, which takes new pictures of the window and puts the [website](../../website/README.md) on qlover.app. It can also go online at any other time.

## The first version on crates.io

The crates workflow logs in as a [trusted publisher](https://crates.io/docs/trusted-publishing), without a secret on GitHub. Only a crate that exists can have one, so publish the first version by hand, and reject the workflow for it:

1. Decide on the names of the crates, which cannot change later.
2. Create a token on crates.io that may publish new crates, and run `cargo login`.
3. Run `cargo publish --locked --workspace` on the commit of the tag. If crates.io refuses some crates, as it limits how many new ones come at once, wait and publish those with `-p`.
4. In the settings of each crate on crates.io, add a trusted publisher: the repository `toyboot4e/qlover`, the workflow `crates.yml` and the environment `release`.
5. Run `cargo logout`, and revoke the token.
