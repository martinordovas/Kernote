# CI/CD

> [!NOTE]
> Part of the [documentation hub](README.md). For the step-by-step server setup see the [deployment guide](deployment.md).

GitHub Actions runs validation on the long-lived branches, deploys preprod after
successful release-branch CI, and packages tagged releases. Feature branches are
not tested on push; open a pull request into `develop`, `main`, or `release/**`
when you want the same checks before merging.

```mermaid
flowchart LR
  F["feature/*"] -->|PR| D["develop"]
  D -->|release branch| R["release/**"]
  R -->|CI success| P["preprod deploy"]
  R -->|merge| M["main"]
  M -->|CI success| PROD["production deploy<br/>(when configured)"]
  R -->|tag vX.Y.Z| REL["GitHub Release"]
```

## Workflows

| Workflow | Trigger | What it does |
| --- | --- | --- |
| `.github/workflows/ci.yml` (`CI`) | Push to `develop`, `main`, `release/**`; pull requests targeting those branches; reusable via `workflow_call` | Rust (with GTK4/libadwaita headers installed): `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace` including desktop-core and server↔desktop sync tests. Web: `npm ci`, Prettier check, generated API contract check, Vitest, production build. |
| `.github/workflows/deploy-preprod.yml` (`Deploy preprod`) | Successful `CI` push run on `release/**`; manual `workflow_dispatch` | SSHes to the preprod host and runs `scripts/deploy-preprod.sh --branch <release branch>`. |
| `.github/workflows/deploy-production.yml` (`Deploy production`) | Successful `CI` push run on `main`; manual `workflow_dispatch` | SSHes to the production host and runs the configured production deploy script. Skipped until configured. |
| `.github/workflows/release.yml` (`Release`) | Push tag `v*` | Runs CI, builds the Linux `kernote-server` + `kernote-desktop` release binaries and production web bundle, uploads the tarball/sha256 artifact, and publishes a GitHub Release. |

`.github/dependabot.yml` opens weekly updates for Cargo, npm (`web/`), and
GitHub Actions.

## Preprod deployment secrets and variables

Create a GitHub Environment named `preprod` (Settings → Environments) and add:

| Name | Kind | Required | Default | Purpose |
| --- | --- | --- | --- | --- |
| `PREPROD_HOST` | secret | yes | — | SSH host of the preprod server. |
| `PREPROD_USER` | secret | yes | — | SSH user (root or passwordless sudo for the deploy script). |
| `PREPROD_SSH_KEY` | secret | yes | — | Private SSH key for that user. |
| `PREPROD_SSH_KNOWN_HOSTS` | secret | no | `ssh-keyscan` | Optional pinned `known_hosts` line(s). |
| `PREPROD_PORT` | variable | no | `22` | SSH port. |
| `PREPROD_DEPLOY_SCRIPT` | variable | no | `/opt/kernote-preprod/repo/scripts/deploy-preprod.sh` | Server-side deploy script path. |

If the required secrets are missing, the workflow emits a warning annotation and
skips deployment instead of failing the release push. The SSH user must be able
to run the deploy script with `sudo -n` (or be root with passwordless sudo).
The script requires root, pulls the requested `release/**` branch itself, builds
and swaps the release, refreshes `/etc/nginx/snippets/kernote-security-headers.conf`
(CSP, nosniff, frame/referrer/permissions policies, HSTS) included by the Nginx
site, and runs local health checks.

## Production deployment secrets and variables

Create a GitHub Environment named `production` once a production server and
server-side deploy script exist:

| Name | Kind | Required | Default | Purpose |
| --- | --- | --- | --- | --- |
| `PROD_HOST` | secret | yes | — | SSH host of the production server. |
| `PROD_USER` | secret | yes | — | SSH user (root or passwordless sudo for the deploy script). |
| `PROD_SSH_KEY` | secret | yes | — | Private SSH key for that user. |
| `PROD_SSH_KNOWN_HOSTS` | secret | no | `ssh-keyscan` | Optional pinned `known_hosts` line(s). |
| `PROD_PORT` | variable | no | `22` | SSH port. |
| `PROD_DEPLOY_SCRIPT` | variable | yes | — | Server-side production deploy script path (e.g. `/opt/kernote-production/repo/scripts/deploy-production.sh`). |

Until all four required values are configured, production deployments are
skipped with a warning annotation. The remote script is invoked as
`sudo -n '<PROD_DEPLOY_SCRIPT>'`.

## Branch flow

- Feature branch → PR into `develop`: CI runs on the PR; no push workflow runs
  on the feature branch itself.
- Merge/push to `develop`: CI only.
- Push to `release/**`: CI → automatic preprod deploy on success.
- Merge/push to `main`: CI → automatic production deploy on success (when
  configured).
- Tag `vX.Y.Z` on a release commit: CI → packaged GitHub Release. The web build
  version script also resolves exact `vX.Y.Z` tags automatically.

## Recommended branch protection

For `develop`, `main`, and `release/**`, require pull requests and the CI jobs
(`Rust checks`, `Web checks`) before merging. Database migrations are embedded
and run on server startup, so a failed CI run should block deployment.
