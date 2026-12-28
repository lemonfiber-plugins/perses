# AGENTS.md — lemonfiber-plugins/perses

> **Start at the roadmap and board on [lemonfiber.app](https://lemonfiber.app),
> rendered from the report of where every unreleased version stands. Then the
> rules** every repository shares:
> [working in the repositories](https://github.com/lemonfiber/spec/blob/main/50-governance/working-in-the-repositories.md)
> and [the rules for agents](https://github.com/lemonfiber/spec/blob/main/50-governance/ai-contributors.md).
> This file holds only what is true of this repository.

## What this repo is

Perses as a first-party lemonfiber plugin, the metrics renderer that stands in for Grafana
behind `metrics.render` (`F14-R31`): `plugin.toml` and the adapter that speaks the
`metrics.render@1` contract in front of Perses. The adapter is the Rust crate at the root,
built on `lemonfiber-adapter-kit` from the core at the commit `Cargo.toml` pins, into the
image the `Dockerfile` builds. `release.yml` publishes that image from every commit on
`main` and from the train's tag.

## The rules you cannot break

- **The plugin id is the service's id** (`ARCH-R266`).
- **Perses is held inside the stack** (`network.internal`), and reaches the core only where
  the operator approves `core@perses` (`ARCH-R990`). The manifest cannot ask for it.
- **Perses is read-only as a whole** (`PERSES_SECURITY_READONLY`), its sign-in on and its
  sign-up off. It locks no dashboard by itself, so with saving on its administrator could
  change a provisioned one (`ARCH-R548`).
- **The administrator's password and the encryption key are minted** (`admin-password`,
  `encryption-key`). The manifest never names one, and no recording holds one. The account
  is a starting file, `config/perses/provisioning/account.json`.
- **The adapter's files are `provisioning/datasource.json` and each
  `provisioning/dashboards/*.json`.** Each is written whole and owner-only, and a
  dashboard's that is no longer generated is taken away. The starting files make the two
  directories, which Perses watches from its start, and the project the dashboards are in.
- **Perses' database is in memory**, on `/tmp`, so what it holds after a start is what its
  provisioning says. Perses never drops what a file no longer names, so a dashboard taken
  away is gone at its next start and `provision` answers `on-restart`. The path stays one
  the image has, with its mode: a scratch path the image lacks belongs to root once the
  container starts a second time.
- **The datasource trusts one certificate**, the one whose digest lemonfiber hands over,
  checked under the name that certificate is made out to. `insecureSkipVerify` is never set.
- **The secret and the datasource carry a mark**, a digest of the address, the key and the
  certificate, since Perses shows neither the key nor the certificate it holds. `provision`
  answers once Perses holds the dashboards and that mark.
- **Perses is healthy only with its modules loaded.** One that could not unpack them answers
  its own health as up and draws nothing until it starts again, so its health is read from a
  module's page, and the adapter is ready only with both modules it needs.
- **The modules are unpacked inside the container**, on `/var/tmp`, never in the directory
  lemonfiber mounts.
- **Recordings are taken, never written by hand**, with `lemonfiber plugin record`: each
  proof's under `recordings/`, each case of the contract's under `conformance/`. The
  `recordings` job takes every one again with the adapter built from the tree.
- **No `unwrap`, `expect`, `panic` or indexing** outside tests. The lints in `Cargo.toml`
  are the core's.
- **The core's crates move with the train.** The `rev` in `Cargo.toml` is the core commit
  `targets.toml` names, the same for every `lemonfiber-*` crate.
- **Every image is pinned by digest.** The tag is the readable name for it and is never
  resolved.
