# multishell-packaging

The `third-party-licenses` program, which writes the licence texts a bundle
carries, and the tests of the scripts that make a bundle. It runs on the machine
that builds and never ships.

## What it leaves out

It links no crate of ours but the tests' shared harnesses. It learns what the
app links by asking Cargo, for each system a build is for, so its list cannot
fall behind a dependency added elsewhere. A crate published with no licence text
stops the build, naming itself.

## Main modules

- `linked_crates`: which crates are compiled into the app and into the
  `multishell` command. Its tests hold that a remote host's build links neither
  GPUI nor `multishell-services`.
- `licence_texts`: each licence text once, under the crates it covers.
- `tests/bundling.rs` and `tests/linux_layout.rs`: what a Mac bundle and a Linux
  prefix hold.
- `tests/helper_builds.rs`: the builds of `multishell` for remote hosts.
- `tests/signing.rs`: the signing certificate and what is signed with it.

## Read more

- [dependencies.md](../../docs/develop/dependencies.md): the libraries, and how
  a licence is added.
- [building-locally.md](../../docs/develop/build/building-locally.md): what the
  scripts make.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
