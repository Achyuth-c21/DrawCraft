# DrawCraft development and releases

DrawCraft is returning to a pre-1.0 development series starting at `0.1.0`.
This is a version-label reset, not a rollback of code or of the native document
format. The previously published `v1.0.0` tag and release remain historical.

## Versioning

- Development/feature branches, such as `feat/33-fonts`, are numbered for tracking
  work, not for release numbering.
- While developing before a stable release, use `0.MINOR.PATCH` (e.g. `0.2.0` for
  features and `0.2.1` for fixes). Do not bump for every individual commit.
  Use numeric X.Y.Z package versions for the full Linux matrix. The pinned nFPM
  2.49.2 strips semver prerelease suffixes from Arch metadata (verified locally);
  do not publish suffixed versions until all formats have an approved mapping.
- `[workspace.package].version` in the root `Cargo.toml` is the single application
  version source, inherited by all workspace crates. Update `Cargo.lock` when the
  workspace version changes, and verify with locked builds.
- `packaging/linux/nfpm.yaml` has a separate native package revision; reset it to
  1 on a new app version, increment it only when rebuilding that same version's
  package (except a reused historical version must exceed its previous revision).
  Do not change the PolyForm license identifier or stored drawing format version
  when bumping the application version.

## Development to a release candidate

1. Develop on numbered branches; review and verify changes before merging into
   `master`. Tests and Linux packaging verification run on master and release pushes,
   including documentation-only release commits.
2. Decide the next version, edit the root `Cargo.toml`, and regenerate the lockfile
   through Cargo (e.g. `cargo check --workspace --offline -j2`). Commit the version
   and lockfile together after checking that no dependencies changed unexpectedly.
3. Once the reviewed release commit is on `master`, create the `release` branch
   there the first time, or fast-forward the existing branch:

   ```sh
   git switch master
   git switch release  # first time: git switch -c release master
   git merge --ff-only master
   git push -u origin release
   ```

4. GitHub Actions runs the existing Linux build/test/package matrix and verifies
   the collected checksums. Only a successful run from `release` can prepare a
   draft GitHub Release for the exact commit and Cargo version. Runs on other
   branches do not publish or create a draft. No workflow publishes automatically.
5. Wait for the workflow to finish before reviewing or publishing the draft.
   Run the offline release-script regressions with
   `python3 packaging/linux/test-release-workflow.py`; they do not contact GitHub.
   Check the version, commit, release notes, artifacts and checksums; smoke-test
   actual installations and compatible `.drawcraft` files. The workflow compares
   exactly 17 expected installer/update assets against every producer manifest
   and the collected checksum manifest. Authenticated API checks fail closed;
   existing drafts, releases and tags are never overwritten. If an upload fails, its
   draft remains marked INCOMPLETE; never publish it. To rebuild the same version,
   deliberately discard only the unpublished draft in GitHub and rerun the
   workflow. Never delete or move a published tag. Once satisfied, publish the
   successfully prepared draft manually in GitHub Releases. AppImage update
   metadata points to GitHub's latest release; explicitly check whether to mark
   the new development release as latest before publishing. If it remains
   historical 1.0.0, AppImage update checks will still target that release.

If the eventual stable version is `1.0.0`, its literal `v1.0.0` tag is already
occupied by the old historical release. Decide on an explicitly approved archive
label/tag migration (preserving its original commit and artifacts) or a new unique
stable tag before publishing. Never silently repoint or delete a published tag.
Native package revision must also exceed the historical 1.0.0-4 (use at least
revision 5 if returning to the identical app version), otherwise it sorts as
an older installation. Alternatively choose a new higher app version; changing
epochs requires a separate migration decision.

## One-time transition from the historical 1.0.0 installation

Package managers sort `0.1.0` below `1.0.0`. An existing installation must make an
explicit one-time transition to the new development package; normal increasing
`0.x.y` updates work afterward. After saving current drawings, use the verified matching local package:
- Fedora: `sudo dnf downgrade ./drawcraft-0.1.0-linux-x86_64.rpm` (resolves dependencies);
  `sudo rpm -Uvh --oldpackage ./drawcraft-0.1.0-linux-x86_64.rpm` is an alternative
  only when dependencies are already satisfied.
- Debian/Ubuntu: `sudo apt install --allow-downgrades ./drawcraft-0.1.0-linux-x86_64.deb`.
- Arch: `sudo pacman -U ./drawcraft-0.1.0-linux-x86_64.pkg.tar.zst`; review the downgrade prompt.
- Flatpak: `flatpak install --user ./drawcraft-0.1.0-linux-x86_64.flatpak` using the same installation scope;
  check the displayed replacement transaction.
- AppImage/portable archive: use the newly verified file directly; retain the old file if desired.

This is an explicit downgrade in version metadata, not a
rollback in features. Do not use `--nodeps`, `--force`, or delete home-directory
files.

The package owns installed executables and desktop resources, not the user's
`~/.drawcraft` library or drawing files. Back up important files before changing
versions. Current development releases support the existing native data; older
readers may reject documents using newly added font variants. If the new release
is not published yet, continue using the historical installation or an explicitly
built development preview.
