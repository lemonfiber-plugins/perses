# Perses for lemonfiber

**Draws what your stack's services measure of themselves, in Perses instead of Grafana.**
lemonfiber draws the same dashboards in its web interface. Install this plugin when you
want them in [Perses](https://perses.dev), an open-source dashboard tool. To build
dashboards of your own, install the Grafana plugin: Perses here only shows what lemonfiber
makes.

## How lemonfiber carries it

lemonfiber collects and keeps the numbers itself. This plugin runs Perses to draw them,
and an adapter that speaks lemonfiber's `metrics.render` contract in front of it: a Rust
crate built on the core's adapter kit, into the image `ghcr.io/lemonfiber-plugins/perses`.

- **Nobody can change anything in it.** Perses cannot lock one dashboard and leave others
  open, so saving is off for everybody. lemonfiber writes the dashboards again when your
  stack changes.
- **Run `lemonfiber hosting install metrics` once.** That keeps lemonfiber collecting the
  numbers and answering Perses, with no window open. Without it Perses has nothing to draw.
- **You sign in as `admin`** with the password lemonfiber makes at install. There is no
  other account, and nobody can sign up.
- **Without signing in, Perses tells which release it is, how it is set up and how often
  it was asked.** That holds no address in your stack, no dashboard and no key.
- **Installing it asks you to approve `core@perses`.** Perses is held inside the stack: it
  cannot reach the internet or your home network. The numbers are kept by lemonfiber,
  outside the stack, so Perses needs your approval to ask for them. It asks with a key that
  opens nothing else, over an encrypted connection to the one certificate lemonfiber
  presents.
- **That key is in one file**, `provisioning/datasource.json` in Perses' own directory,
  which only the account your stack runs as can read.
- **A new container takes up to half a minute to answer**, unpacking 266 MB of modules inside
  itself. They are in none of your folders, and go with the container.

## What is here

| Path | What it is |
| --- | --- |
| `plugin.toml` | The plugin's manifest |
| `Cargo.toml`, `src/` | The adapter, built on `lemonfiber-adapter-kit` |
| `Dockerfile` | The adapter's image |
| `config/perses/` | The files Perses' directory starts with |
| `recordings/` | What the pinned Perses answered each proof |
| `conformance/` | One recording per case of `metrics.render@1`, answered by the adapter in front of the pinned Perses |
| `targets.toml` | The lemonfiber its checks run against, and the core the adapter is built on |
| `proofs.json` | What those checks said, committed |
| `status.toml` | The requirements this repository holds |

## Checks

The plugin verdict is one job of spec's
[`first-party-plugin`](https://github.com/lemonfiber/spec/blob/main/.github/workflows/first-party-plugin.yml)
workflow: the manifest as the lemonfiber `targets.toml` names reads it, every proof
against its recording, and every pinned digest. `rust.yml` holds the adapter to its
format, lints, tests, every line covered and its dependency policy. This repository
holds no Python of its own. `just ci` runs the gates that need nothing but this tree.

## Licence

The adapter and the data in this repository are under the licence in `LICENSE`.
Perses itself is under Apache-2.0 and is not distributed here: this repository names an
image, it does not contain one.
