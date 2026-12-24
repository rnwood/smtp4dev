# Maintainer and Release Guide

This page documents repository operations, CI/CD, packaging and the website for smtp4dev maintainers.

## Repository and ownership

- GitHub repository: `smtp4dev/smtp4dev.github.io` (organization `smtp4dev`, renamed from `rnwood/smtp4dev` so GitHub Pages serves at the domain root).
- Website: <https://smtp4dev.github.io/>
- Docker Hub image: `rnwood/smtp4dev` (Docker Hub namespace remains `rnwood`).
- NuGet package/.NET tool: `Rnwood.Smtp4dev`.
- winget identifiers: `Rnwood.Smtp4dev` and `Rnwood.Smtp4dev.Desktop`.

## GitHub configuration

| Name | Kind | Purpose |
|---|---|---|
| `DOCKERHUB_USERNAME` | repository variable | Docker Hub account for image pushes |
| `NUGET_USER` | repository variable | NuGet user/profile for Trusted Publishing login (`rnwood` currently) |
| `DOCKERHUB_TOKEN` | repository secret | Docker Hub password/token |
| `WINGET_TOKEN` | repository secret | GitHub token used to update `rnwood/winget-pkgs` fork and open winget PRs |
| `ACTIONS_SECRET` | repository secret | Additional actions secret; do not print or commit |
| `GITHUB_TOKEN` | automatic | Release comments, Pages deployment, workflow dispatches |

NuGet Trusted Publishing must reference owner `smtp4dev`, repository `smtp4dev.github.io`, workflow `ci.yml` (and the expected environment/user). If the policy is tied to another account, update `NUGET_USER`/the policy together.

GitHub Pages is configured with **Source: GitHub Actions** (`build_type=workflow`) and HTTPS. If the repository/domain is moved again, update the Pages settings and the site defaults (`BASE_PATH`, `SITE_ORIGIN`, `GITHUB_REPO`) and the link constants in `site/scripts/lib/common.mjs`.

## Workflows

| Workflow | Trigger | What it does |
|---|---|---|
| `.github/workflows/ci.yml` | push/pull_request/workflow_dispatch | Builds/tests .NET, builds frontend, creates release assets, Docker images, NuGet package, GitHub release notes and release/prerelease publishing. Pull requests run validation; tags drive releases. |
| `.github/workflows/pages.yml` | push to `master`, tags `*.*.*`, manual | Builds the static website/docs snapshots with Node and deploys `site/dist` to GitHub Pages. |
| `.github/workflows/integration-articles.yml` | pull_request/push/manual | Runs the 16 tested CLI/API framework fixtures behind `/guides/integration-testing/`. |
| `.github/workflows/winget-stable.yml` | release published/repository_dispatch/manual | Publishes `Rnwood.Smtp4dev` and `Rnwood.Smtp4dev.Desktop` updates to winget for stable releases. |
| `.github/workflows/cleanup-releases.yml` | release published/dispatch/manual | Deletes older `-ci` pre-release tags/releases, keeping the latest 20. |
| `.github/workflows/notify-pr-failure.yml` | `workflow_run` completion of Build and Release | Comments on @copilot-assigned PRs when the build fails. See [PR Failure Notifications](pr-failure-notifications.md). The script's API repo constants are set to `smtp4dev/smtp4dev.github.io`; update them if the repository moves again. |
| `.github/workflows/pr-title-check.yml` | pull_request opened/edited/synchronize | Validates Conventional Commit PR titles. See [PR Title Validation](pr-title-validation.md). |
| `.github/workflows/cla.yml` | issue_comment/pull_request_target | CLA Assistant signature checks/storage. See [CLA Management](CLA_MANAGEMENT.md). |
| `.github/workflows/rebase.yml` | issue comment containing `/rebase` | Rebase bot for PRs. |

## Release process

1. Ensure `master` is green (unit/integration tests, website build/checks, integration articles).
2. Create and push a stable tag matching `X.Y.Z` (for example `3.20.0`) according to the project versioning policy. CI computes version/tag metadata, builds:
   - standalone archives: `win-x64`, `win-arm64`, `Desktop-win-x64`, `linux-x64`, `linux-arm64`, `linux-arm`, `linux-musl-x64`, `noruntime`;
   - Docker manifests: Linux amd64, Linux ARM64, Windows ltsc2019/amd64, Windows ltsc2022/amd64, pushed as tag + moving tags (`latest`, `v3`, `v3.<minor>`/`prerelease` as appropriate);
   - `.NET global tool` package pushed to NuGet;
   - GitHub release with generated release notes and uploaded zip assets.
3. CI dispatches cleanup and winget workflows. Verify the winget PRs and NuGet publication succeeded.
4. Stable tag pushes also trigger `pages.yml`, which builds versioned docs snapshots and deploys the website root.
5. Pre-release/CI tags contain `-ci`; they exercise packaging without moving stable tags and are cleaned up by `cleanup-releases.yml`.

Notes:

- Release notes are generated from the template inside `.github/workflows/ci.yml` (`$notesTemplate`). Update that template when new install channels/assets are added.
- `cleanup-releases.yml` only deletes old `-ci` releases; stable releases remain.
- Build artifacts/zip assets currently do not include checksums/signatures; add verification guidance if checksums are introduced.

## Website and documentation publishing

- The website source lives in `site/`; see [site/README.md](../../site/README.md).
- `site/scripts/lib/common.mjs` defaults to root base path `/` and origin `https://smtp4dev.github.io` for the organization Pages repository.
- Versioned docs are generated at build time with `git archive` from every stable tag containing `docs/`. The unversioned `/docs/` pages show the latest stable tag's content behind the version dialog.
- **Editing `docs/` on `master` does not update the live versioned docs until the next stable release tag is created.** Run the repository docs validation locally and ensure links/fences/config reference are correct before tagging.
- Hidden legacy pages in old tags (`Home.md`, `TUI.md`, old `stress-test-memory-leak.md`) remain hidden in historical snapshots via `HIDDEN_PAGES` in `site/scripts/lib/docs.mjs`; they are removed/relocated in current docs.
- The Pages workflow deploys on every push to `master`, but the docs content comes from tags; website code/guides/home page changes go live immediately, docs markdown changes wait for the next release tag.
- When moving to a custom domain: set `BASE_PATH=/` and `SITE_ORIGIN=https://your.domain` in the site build environment, add `public/CNAME`, update `docs/README.md`/`README.md` and release-note template links, update GitHub Pages custom domain and DNS, then verify HTTPS enforcement.

## Manual recovery checks

- If Pages deployment fails, run `cd site && npm ci && npm run build && npm test`; check the Pages workflow logs and that full git history/tags were fetched (`fetch-depth: 0`).
- If NuGet login fails, verify Trusted Publishing policy and `NUGET_USER` variable.
- If winget publication fails, verify `WINGET_TOKEN`, the `rnwood/winget-pkgs` fork and release assets named in `winget-stable.yml`.
- If Docker manifest creation fails, confirm all platform image jobs pushed their tag before the manifest job runs.
- For repository links after an org/name change, search for old `rnwood/smtp4dev` URL references (excluding Docker Hub image `rnwood/smtp4dev` and NuGet/winget IDs) and workflow hard-coded repos.
