# Release process

Flathub is the primary install and update channel for the native Linux x86_64 app. GitHub hosts test builds, release history and fallback downloads. This workflow is planned. Automation starts once the Rust workspace and Flatpak manifest exist.

## Flathub readiness

- Choose a permanent application ID and independent branding early. Prepare an icon, desktop entry, AppStream metadata, screenshots and licence notices.
- During the first sandbox experiment, test device access and virtual input on a clean Bazzite host. A preinstalled udev rule or elevated permissions can hide first-run failures. Record every prompt and host step. Aim for installation and updates through the software center without terminal commands.
- Review [Flathub requirements](https://docs.flathub.org/docs/for-app-authors/requirements) before packaging. Use publicly available, pinned sources and verify an offline build with dependencies available. Keep the GitHub bundle out of the Flathub build inputs.
- Under the [generative AI policy](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy), a human must author the Flathub manifest without AI assistance and personally handle the submission and review correspondence. Track the affected parts and approximate extent of AI-generated material included in the application or packaging for disclosure. Acceptance is subject to review.

## From a change to a download

| Trigger | GitHub Actions | What users see |
| --- | --- | --- |
| Pull request | Check formatting, Clippy, tests and synthetic pose replay. Validate the Flatpak build when packaging or application code changes. | Check results on the PR |
| Merge to main | Build the Flatpak and run a sandboxed smoke test with synthetic input. Keep the bundle for three days. | A short-lived test build for contributors |
| Candidate tag such as `v0.1.0-rc.1` | Check the version, rerun validation, build the bundle and generate SHA-256 checksums. Create a GitHub prerelease. | An opt-in test download with known limitations |
| Stable tag such as `v0.1.0` | Build and validate the final version once. Attach the bundle and checksums to a **draft** GitHub Release. | The previous stable version remains available until a maintainer publishes the draft |

## Maintainer checklist

1. Prepare a release PR with the version, AppStream metadata and short notes. Use the same version in Cargo and desktop metadata. A tag adds the leading `v`. Keep candidate and stable version identifiers distinct.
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
