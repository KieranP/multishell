# Signing a local build

On a Mac a permission the user grants, such as access to Documents or the
microphone, is held by TCC, the system's permission database. This is about
keeping those grants from build to build and letting a pane's programs ask for
them.

## The certificate

- **A local build is signed by a certificate, not ad hoc.** A grant is keyed to
  the build's designated requirement, and an ad-hoc one is a bare hash of the
  code, so every build would ask again for everything and a ticked box deny in
  silence. Cost: a setup step before the first build.
- **Disclaiming responsibility for the shells instead is no way out**: it would
  mean owning the pty spawn, and the name in the prompt would then be an
  unsigned binary, which TCC refuses rather than asks about.
- **`scripts/make-signing-identity.sh` makes the certificate once.** It is its
  own root and no other machine trusts it; it only stops the local build's
  identity moving under TCC.
- **Without the certificate the build signs ad hoc and says so**, as a fresh
  clone still has to build. Where signing with it fails the build says why
  first, a silent fall back being what the certificate exists to avoid.

### The script's quirks

- **The PKCS#12 it imports carries a throwaway password**, because
  Security.framework will not verify the MAC of an empty-password one and
  reports a wrong password whoever wrote it. Nothing it guards is secret.
- **That bundle uses PBE-SHA1-3DES and a SHA-1 MAC on purpose.** OpenSSL 3
  defaults to PBES2 and a SHA-256 MAC, which Security.framework cannot read
  either and reports the same way. OpenSSL 3 and the LibreSSL at
  `/usr/bin/openssl` both accept the flags.
- **Trust is set for code signing alone, in the user's own domain**, so it needs
  no administrator and touches nothing else; macOS asks for the login password.
  A refusal is not fatal, as codesign signs with an untrusted identity and only
  `codesign --verify` minds.
- **`add-trusted-cert` is given no `-k`.** The import already added the
  certificate, and a second copy under the same name makes
  `codesign --sign "Multishell Dev"` ambiguous.
- **The script test-signs a probe before it ends**, so a failure, or a dialog
  from the keychain, comes while it is about the script rather than mid-build.
  It prints the designated requirement, which names the certificate rather than
  a hash.

## The hardened runtime

- **A local build has it too, not a release alone.** Notarisation requires it,
  so a local build runs under what a notarised one will rather than meeting it
  at release.
- **It costs the build nothing.** The app links no third-party dylib,
  libghostty-vt being static, so library validation has nothing to refuse, and
  the designated requirement is unchanged, so existing grants survive.
- **A debug build is signed with `get-task-allow` as well**, as the runtime
  otherwise denies the debugger outright: lldb refuses to attach. It is added to
  a copy of the entitlements file rather than kept in the tree, because a
  release carrying it is refused notarisation.
- **A timestamp goes on only for a Developer ID identity**, being a call to
  Apple's server that a local build would fail offline for nothing.
- **The debug tools add no entitlement.** `proc_pid_rusage` and the
  `KERN_PROCARGS2` sysctl answer for any process of the same user, so the
  sampler reads a pane's processes without `task_for_pid` and the debugger
  entitlement that would cost. A process another user owns, `sudo` for one, is
  refused and left out of the memory table.

## Entitlements

- **One entitlement is this app's own**, for the AppleScript that links the CLI
  into `/usr/local/bin`, the one Apple event it sends. The rest are for a pane:
  a coding agent takes dictation, a CLI reads a calendar or flashes a board, and
  macOS holds this app responsible.
- **TCC checks the responsible app's entitlements, not those of the process
  making the call** as the documentation reads. Two copies of the bundle, one
  holding the pane set and one not, each read the Photos library from a pane:
  the first prompted, naming itself; the second was refused and never asked. So
  a terminal holding none of these denies its panes a service the user was never
  asked about.
- **Holding an entitlement permits asking and grants nothing**, the answer still
  being the user's. iTerm2 and Ghostty declare much the same list.
- **The set is every Resource Access entitlement Xcode defines but printing**,
  read out of its own capability list. `com.apple.security.print` is a sandbox
  key with no privacy prompt behind it, so an unsandboxed pane prints without
  it.
- **The `cs.` group is deliberately absent.** It is about this app's own code,
  which has no JIT, no third-party dylib and sets no dyld variables. A child's
  JIT is the child's business.

## Usage strings

- **A usage string does not replace an entitlement, nor the other way round.**
  An entitlement is in the signature and says what may be asked for; a usage
  string is data in the bundle and is the sentence in the alert. What a missing
  string costs is in develop/permissions.md.
- **There are more strings than entitlements**, as several services have a
  string and no entitlement to hold.
- **Calendars and reminders carry the older key and the newer split both**,
  because the string shown is the responsible app's and the asking CLI may be
  linked against either SDK.
