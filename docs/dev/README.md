# Developer and Maintainer Documentation

This directory is for people developing smtp4dev itself, maintaining the repository and CI/CD pipelines, or releasing packages. If you are installing or using smtp4dev, start at the [user documentation](../README.md).

## Contents

### Contributing and development

- [Development Guide](development-guide.md) — architecture, prerequisites, build, run, frontend workflow and test commands
- [Testing and stress tests](stress-test-memory-leak.md) — internal memory-leak/search stress-test notes

### Maintainer and release operations

- [Maintainer and Release Guide](release-guide.md) — release process, GitHub Actions, NuGet/winget/Docker publishing and the website
- [PR Failure Notifications](pr-failure-notifications.md) — automated build-failure comments on @copilot-assigned PRs
- [PR Title Validation](pr-title-validation.md) — Conventional Commits title enforcement
- [CLA Management](CLA_MANAGEMENT.md) — Contributor License Agreement automation and signature storage

## Pull request requirements

All pull requests must have titles following the [Conventional Commits](https://www.conventionalcommits.org/) specification. This is validated by the `PR Title Check` workflow. See the main [Contributing Guidelines](../../CONTRIBUTING.md) for the contributor process, types and examples, and [CLA Management](CLA_MANAGEMENT.md) for the CLA requirement.

## For users

Installation, configuration, web UI, API, testing and client setup documentation starts at [docs/README.md](../README.md).
