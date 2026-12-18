# Release process

[Headway Flatpak](../.github/workflows/flatpak.yml) builds x86_64 test bundles on branch pushes, pull requests and manual runs. Artifacts expire after three days. Release candidate tags publish a prerelease with the verified Flatpak and checksum. Stable tags create a draft for maintainer review. Flathub submission remains separate.

## Test a bundle

Extract the GitHub Actions artifact and run these commands from the extracted directory with Flatpak 1.16 or later and Flathub configured.

```sh
sha256sum -c Headway.flatpak.sha256
flatpak install --user ./Headway.flatpak
flatpak run io.github.simondelacourt.Headway --check-runtime
flatpak run io.github.simondelacourt.Headway
```

The check loads both models without starting the camera. The test branch uses GNOME 50. The bundle includes the Linux app and CPU runtime. Development builds bundle the [source-built receiver](../bridge/README.md) for per-game setup. Sandbox profiles and calibration start fresh and are stored separately from native builds.

The app requests raw USB access for libusb, network sharing for loopback pose delivery, graphics acceleration and desktop display access. The USB and network permissions are broader than a single tracker or localhost. Host device permissions still apply. The test bundle installs no udev rules. Only explicit confirmation in Games switches a selected Proton prefix to Headway.

## Build locally

Run `bash packaging/build-flatpak.sh` from the checkout on x86_64 Linux with Rust 1.94 with the rust-src component, GTK4 and libusb development files, GLib tools, pkg-config, curl, desktop-file-utils and Flatpak 1.16 or later. This stages a release binary built on the host. The workflow pins a Debian 13 build environment for runtime compatibility. It checks the ONNX Runtime archive checksum and loads the models before export. The bundle and checksum are written under `dist/`.

## Flathub readiness

- Confirm ownership of io.github.simondelacourt.Headway, prepare screenshots and review the AppStream metadata and licence notices.
- During the first sandbox experiment, test device access and virtual input on a clean Bazzite host. A preinstalled udev rule or elevated permissions can hide first-run failures. Record every prompt and host step. Aim for installation and updates through the software center without terminal commands.
- Review [Flathub requirements](https://docs.flathub.org/docs/for-app-authors/requirements) before packaging. Use publicly available, pinned sources and verify an offline build with dependencies available. Keep the GitHub bundle out of the Flathub build inputs.
- Under the [generative AI policy](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy), a human must author the Flathub manifest without AI assistance and personally handle the submission and review correspondence. Track the affected parts and approximate extent of AI-generated material included in the application or packaging for disclosure. Acceptance is subject to review.

## Release automation

| Trigger | GitHub Actions | What users see |
| --- | --- | --- |
| Pull request | Test the Rust workspace and GTK app, then build the Flatpak. | Check results on the PR |
| Merge to main | Build the Flatpak and check model loading before export. Keep the bundle for three days. | A short-lived test build for contributors |
| Candidate tag such as `v0.1.0-rc.1` | Check the version, rerun validation, build the bundle and generate SHA-256 checksums. Create a GitHub prerelease. | An opt-in test download with known limitations |
| Stable tag such as `v0.1.0` | Build and validate the final version once. Attach the bundle and checksums to a **draft** GitHub Release. | The previous stable version remains available until a maintainer publishes the draft |

## Maintainer checklist

1. Prepare a release PR with the version, AppStream metadata and short notes in `docs/releases/vX.Y.Z.md` or `docs/releases/vX.Y.Z-rc.N.md`. Update the Headway version in `concept/Cargo.lock` too. Use the same version in Cargo and desktop metadata. A tag adds the leading `v`. Keep candidate and stable version identifiers distinct.
2. Tag a reviewed commit from main. Limit release writes to the publishing job. Keep pull request jobs read-only and pin third-party actions to reviewed commit hashes.
3. Invite testers to try a prerelease. Record the build hash, Proton version and results for each game. Fixes get a fresh candidate tag.
4. For stable, compare changes since the accepted candidate. Download the exact draft bundle, verify its checksum and run the [driving benchmark](TESTING.md#driving-benchmark) with a real Tobii 5 in **both ETS2 and ATS**. Check clean install, upgrade, saved calibration, reconnect, pause and recenter. Record results against the draft checksum. A hosted runner cannot verify these hardware checks.
5. Publish the tested draft without rebuilding. If the bundle fails, hold publication and cut a corrected version. Never replace a published file under an existing version.
6. Verify that the public download matches the tested checksum. Link to the previous working release and include recovery instructions if settings changed.

## Release notes

Lead with what changed for drivers. Include the download, installation and upgrade steps, tested game and Proton versions, known issues and any action needed to preserve profiles. Keep detailed commit history behind a comparison link.

## Cost and distribution

Use standard GitHub-hosted Linux runners for the public repository. Cancel superseded PR runs. Keep temporary bundles short-lived and cache only reusable dependencies within the included allowance. Store durable downloads on GitHub Releases. Review [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions) if visibility, runner class or storage changes.

Evaluate the [Flatpak build action](https://github.com/flatpak/flatpak-github-actions) for CI. Keep GitHub automation separate from Flathub submission.

## Flathub publication and updates

1. After the first stable source release passes the hardware checks, a maintainer handles the initial Flathub submission. Keep prereleases on GitHub while awaiting acceptance.
2. For later stable versions, follow [Flathub maintenance guidance](https://docs.flathub.org/docs/for-app-authors/maintenance). Test the Flathub build from the same tagged source before merging the update. A successful GitHub build cannot verify the separately built Flathub package.
3. After publication, confirm the listing and version in a software center. Test a fresh install and an update from the previous stable release. Verify that calibration, game profiles, device access and cab movement survive in ETS2 and ATS. Record any manual setup. Point the README’s main install link to the verified listing.
