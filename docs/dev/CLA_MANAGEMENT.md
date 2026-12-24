# CLA Management for Maintainers

## Overview

smtp4dev requires external contributors to sign the [Contributor License Agreement](../../CLA.md) before a pull request can be merged. Signing is automated by the `CLA Assistant` GitHub Actions workflow (`.github/workflows/cla.yml`, action `contributor-assistant/github-action@v2.6.1`).

## How it works

### Automatic checking

The workflow runs on `pull_request_target` events (`opened`, `closed`, `synchronize`) and on `issue_comment` creation. On a PR it checks whether all contributors have signed; on an issue comment it processes sign/re-check commands.

### For new contributors

1. A new contributor opens a PR.
2. The CLA Assistant posts a comment asking them to sign the CLA.
3. The contributor reads the CLA document at [CLA.md](../../CLA.md).
4. They comment exactly:

   ```text
   I have read the CLA Document and I hereby sign the CLA
   ```

5. The CLA Assistant records the signature in `signatures/version1/cla.json` on the `clas` branch and updates the PR status. Signing is required once per contributor.

### Allowlisted users

The workflow allowlist is defined in `.github/workflows/cla.yml`:

```yaml
allowlist: rnwood,dependabot[bot],copilot,Copilot,copilot-swe-agent[bot],renovate[bot],renovate,web-flow
```

These accounts are exempt from CLA checks. Keep this list in sync when adding bots/maintainers.

## Signature storage

- Stored in `signatures/version1/cla.json` (on the workflow's `clas` branch, not necessarily `master`).
- Created automatically on the first signature.
- Contains JSON records of signed contributors and timestamps.
- Do not edit manually; let the action manage it.

## Managing the CLA

### Updating the allowlist

1. Edit `.github/workflows/cla.yml`.
2. Update the `allowlist` value.
3. Commit/push to `master`.

### Forcing a re-check

Comment `recheck` on the pull request.

### Updating the CLA document

1. Update [../../CLA.md](../../CLA.md) with the new terms.
2. Decide whether existing signatures remain valid or contributors must re-sign.
3. If re-signing is required, change the signature file path (for example `signatures/version2/cla.json`) in the workflow and arrange for existing signatures to be cleared/migrated.
4. Update `path-to-document` in `.github/workflows/cla.yml` if the repository location changes.

## Troubleshooting

### CLA check not running

- Confirm `.github/workflows/cla.yml` exists on the default branch and Actions are enabled.
- Check workflow permissions (`actions: write`, `contents: write`, `pull-requests: write`, `statuses: write`).
- For comment commands, ensure the comment body exactly matches the sign phrase or `recheck`.

### Signatures not being saved

- Verify the bot has write access to the repository.
- Check that the `clas` branch (configured by `branch: 'clas'`) exists or can be created and is not protected in a way that blocks the action.
- Review the CLA Assistant job logs.

### False positives/negatives

- Check the allowlist for typos; usernames are matched as configured (case-sensitive in the allowlist).
- Verify the contributor's GitHub username matches exactly.
- Inspect `signatures/version1/cla.json` on the `clas` branch.

## Security notes

- The workflow runs with `pull_request_target` and write permissions; do not add untrusted PR code execution to this workflow.
- `GITHUB_TOKEN` is provided by GitHub Actions; no extra PAT is required.
- The CLA document is at the repository root ([CLA.md](../../CLA.md)); the workflow link points to `smtp4dev/smtp4dev.github.io/blob/master/CLA.md`. Update that URL if the repository moves.
