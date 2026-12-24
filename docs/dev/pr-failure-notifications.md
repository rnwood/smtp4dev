# PR Failure Notifications

smtp4dev uses a GitHub Actions workflow to notify `@copilot` when a pull request build fails.

## How it works

The workflow is defined in `.github/workflows/notify-pr-failure.yml` and is triggered by `workflow_run` when the **Build and Release** workflow completes.

1. It runs only when the triggering workflow run was a `pull_request` event and its conclusion is `failure`.
2. It determines the PR number from the workflow run (`pull_requests[0].number`), falling back to the API to find the PR associated with the commit.
3. It looks up the PR and proceeds only if `copilot` is among the assignees. If the assignee lookup fails, it logs a warning and attempts the notification as a fallback.
4. It posts a PR comment mentioning `@copilot`, with:
   - the workflow run ID and URL;
   - the short source commit SHA and instructions to verify it is the latest commit on the branch;
   - commands to inspect the run, failed jobs/steps and failed logs via the GitHub CLI/API:
     - `gh run view <RUN_ID> --repo smtp4dev/smtp4dev.github.io --json status,conclusion,headSha`
     - `gh run view <RUN_ID> --repo smtp4dev/smtp4dev.github.io --json jobs --jq '.jobs[] | select(.conclusion == "failure") | {name: .name, failedSteps: [.steps[] | select(.conclusion == "failure") | .name]}'`
     - `gh run view <RUN_ID> --repo smtp4dev/smtp4dev.github.io --log-failed`

The notification is advisory; a failure to post the comment is logged as a warning and does not fail the workflow.

## Permissions and secrets

The workflow uses `GITHUB_TOKEN` with:

```yaml
permissions:
  contents: read
  pull-requests: write
  issues: write
```

No custom PAT is required. The workflow must be present on the default branch for `workflow_run` to fire for PR runs.

## Configuration and maintenance

- Repository owner/name constants in the script must match the current repository (`smtp4dev/smtp4dev.github.io`). Update them if the repository is renamed or moved to another organization.
- The PR assignee check looks for `login -eq "copilot"`; update it if the assistant account changes.
- The workflow deliberately relies on the GitHub Actions API/CLI instead of Azure DevOps. Earlier documentation described an `azure-pipelines.yml`/`NotifyOnFailure` stage; that pipeline no longer exists.

## Troubleshooting

- **No comment on a failed PR build:** confirm the failed workflow is named `Build and Release` (the `workflows` filter), the PR is assigned to `copilot`, and the workflow exists on the default branch.
- **Comment says PR not assigned to copilot:** assign `copilot` to the PR and re-run/re-open/fail a build, or use a manual comment for assistance.
- **Assignee lookup warning:** GitHub API/rate-limit/permission failure; the workflow still attempts to post.
- **Commenting failed:** check workflow permissions (`pull-requests: write`, `issues: write`) and that `GITHUB_TOKEN` is available.
- **Old commit SHA in the comment:** the workflow includes a check for the latest commit; if a newer commit exists, the notification is intentionally ignored by the assistant.
