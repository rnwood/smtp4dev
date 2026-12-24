# Maintainer and Release Guide

This page documents repository operations, CI/CD, packaging and publishing for smtp4dev maintainers.

## Repositories and ownership

- **Main application repository:** `smtp4dev/smtp4dev` (organization `smtp4dev`).
- **Documentation website repository:** `smtp4dev/smtp4dev.github.io` — GitHub Pages serves this organization site repository at <https://smtp4dev.github.io/>.
- **Docker Hub image:** `rnwood/smtp4dev` (Docker Hub namespace remains `rnwood`).
- **NuGet package/.NET tool:** `Rnwood.Smtp4dev`.
- **winget identifiers:** `Rnwood.Smtp4dev` and `Rnwood.Smtp4dev.Desktop`.

The website repository builds the static site from its own `main`/`master` branch and reads documentation Markdown plus stable git tags from the main `smtp4dev/smtp4dev` repository.

## GitHub configuration

Configure these on the **main application repository**:

| Name | Kind | Purpose |
|---|---|---|
| `DOCKERHUB_USERNAME` | repository variable | Docker Hub account for image pushes |
| `NUGET_USER` | repository variable | NuGet user/profile for Trusted Publishing login (`rnwood` currently) |
| `DOCKERHUB_TOKEN` | repository secret | Docker Hub password/token |
| `WINGET_TOKEN` | repository secret | GitHub token used to update `rnwood/winget-pkgs` fork and open winget PRs |
| `ACTIONS_SECRET` | repository secret | Additional actions secret; do not print or commit |
| `GITHUB_TOKEN` | automatic | Release comments, workflow dispatches, packaging |

NuGet Trusted Publishing must reference owner `smtp4dev`, repository `smtp4dev`, workflow `ci.yml` (and the expected environment/user). If the policy is tied to another account, update `NUGET_USER`/the policy together.

The website repository needs GitHub Pages configured with **Source: GitHub Actions** (`build_type=workflow`). Its build environment needs read access to `smtp4dev/smtp4dev` (public, so `GITHUB_TOKEN` with default checkout works). No custom repository secrets are normally required for website or integration-fixture builds.

If the GitHub Pages environment has custom branch policies, allow the website repository's default branch (`master`) so the Pages workflow can deploy. If publishing from tags in the website repo, allow the relevant tag pattern as well.

## Workflows in the main repository

| Workflow | Trigger | What it does |
|---|---|---|
| `.github/workflows/ci.yml` | push/pull_request/workflow_dispatch | Builds/tests .NET, builds frontend, creates release assets, Docker images, NuGet package, GitHub release notes and release/prerelease publishing. Pull requests run validation; tags drive releases. |
| `.github/workflows/winget-stable.yml` | release published/repository_dispatch/manual | Publishes `Rnwood.Smtp4dev` and `Rnwood.Smtp4dev.Desktop` updates to winget for stable releases. |
| `.github/workflows/cleanup-releases.yml` | release published/dispatch/manual | Deletes older `-ci` pre-release tags/releases, keeping the latest 20. |
| `.github/workflows/notify-pr-failure.yml` | `workflow_run` completion of Build and Release | Comments on @copilot-assigned PRs when the build fails. See [PR Failure Notifications](pr-failure-notifications.md). |
| `.github/workflows/pr-title-check.yml` | pull_request opened/edited/synchronize | Validates Conventional Commit PR titles. See [PR Title Validation](pr-title-validation.md). |
| `.github/workflows/cla.yml` | issue_comment/pull_request_target | CLA Assistant signature checks/storage. See [CLA Management](CLA_MANAGEMENT.md). |
| `.github/workflows/rebase.yml` | issue comment containing `/rebase` | Rebase bot for PRs. |

## Workflows in the website repository

| Workflow | Trigger | What it does |
|---|---|---|
| `.github/workflows/pages.yml` | push to `master`, daily schedule (if configured), `workflow_dispatch` | Checks out the website repo and `smtp4dev/smtp4dev` (full tags into `smtp4dev-main`), builds versioned docs and guides, runs site/docs checks and deploys `dist/` to GitHub Pages. |
| `.github/workflows/integration-articles.yml` | pull_request/push/manual | Runs the 16 tested CLI/API framework fixtures behind `/guides/integration-testing/`. |

Because Pages runs in the website repository, a new stable tag in the main repository does **not** automatically deploy fresh docs unless the website workflow is triggered. After a release tag, run the website workflow manually:

```bash
gh workflow run pages.yml --repo smtp4dev/smtp4dev.github.io --ref master
```

(A scheduled run also picks up new main-repo tags; add a repository dispatch/token if immediate automatic triggering is required.)

## Release process

1. Ensure `master` is green in the main repository (unit/integration tests, website checks in the website repo).
2. Create and push a stable tag matching `X.Y.Z` (for example `3.20.0`) to `smtp4dev/smtp4dev`. CI computes version/tag metadata, builds:
   - standalone archives: `win-x64`, `win-arm64`, `Desktop-win-x64`, `linux-x64`, `linux-arm64`, `linux-arm`, `linux-musl-x64`, `noruntime`;
   - Docker manifests: Linux amd64, Linux ARM64, Windows ltsc2019/amd64, Windows ltsc2022/amd64, pushed as tag + moving tags (`latest`, `v3`, `v3.<minor>`/`prerelease` as appropriate);
   - `.NET global tool` package pushed to NuGet;
   - GitHub release with generated release notes and uploaded zip assets.
3. CI dispatches cleanup and winget workflows within the main repository (`repos/smtp4dev/smtp4dev/dispatches`). Verify the winget PRs and NuGet publication succeeded.
4. Trigger the website Pages workflow (`pages.yml` in `smtp4dev/smtp4dev.github.io`) so the new stable tag becomes the latest versioned docs snapshot.
5. Pre-release/CI tags contain `-ci`; they exercise packaging without moving stable tags and are cleaned up by `cleanup-releases.yml`.

Notes:

- Release notes are generated from the template inside `.github/workflows/ci.yml` (`$notesTemplate`). Update that template when new install channels/assets are added.
- `cleanup-releases.yml` only deletes old `-ci` releases; stable releases remain.
- Build artifacts/zip assets currently do not include checksums/signatures; add verification guidance if checksums are introduced.

## Website and documentation publishing

- The website repository `smtp4dev/smtp4dev.github.io` contains the site source at its root (`scripts/`, `src/`, `public/`, `testing/` and `.github/workflows/`).
- The website build defaults to base path `/` and origin `https://smtp4dev.github.io`.
- `docs/` Markdown remains in the main repository. The Pages workflow checks out the main repository into `smtp4dev-main` and sets `SMTP4DEV_REPO_DIR` so the docs build can run `git archive <tag> docs` for every stable tag.
- Versioned docs are immutable snapshots from stable tags. The unversioned `/docs/` pages show the latest stable tag's content behind the version dialog.
- **Editing `docs/` on `master` in the main repository does not update the live versioned docs until a new stable release tag is created and the website Pages workflow runs.**
- Repository docs validation (`scripts/check-repo-docs.mjs`) reads the main repo via `SMTP4DEV_REPO_DIR` (or sibling checkout) and validates relative links, code fences, required pages, every config property, every CLI flag and `appsettings.json` JSONC.
- Hidden legacy pages in old tags (`Home.md`, `TUI.md`, old `stress-test-memory-leak.md`) remain hidden in historical snapshots via `HIDDEN_PAGES` in the website's `scripts/lib/docs.mjs`; they are removed/relocated in current docs.
- When moving to a custom domain: set `BASE_PATH=/` and `SITE_ORIGIN=https://your.domain` in the website build workflow, add `public/CNAME`, update website/source links in the main repository release-note template and docs, update GitHub Pages custom domain/DNS, then verify HTTPS enforcement.

## Manual recovery checks

- If Pages deployment fails, run the website repository's `npm ci && npm run build && npm test` locally with `SMTP4DEV_REPO_DIR` pointing at a full clone of `smtp4dev/smtp4dev` (including tags); check workflow logs and that the main-repo checkout used `fetch-depth: 0`.
- If the deploy job fails immediately without steps, check the website repository's `github-pages` environment branch/tag policy.
- If NuGet login fails, verify Trusted Publishing policy (`smtp4dev/smtp4dev`/`ci.yml`) and `NUGET_USER` variable.
- If winget publication fails, verify `WINGET_TOKEN`, the `rnwood/winget-pkgs` fork and release assets named in `winget-stable.yml`.
- If Docker manifest creation fails, confirm all platform image jobs pushed their tag before the manifest job runs.
- For repository links after an org/name change, search for old repository URL references (excluding Docker Hub image `rnwood/smtp4dev` and NuGet/winget IDs) and workflow hard-coded repos.
