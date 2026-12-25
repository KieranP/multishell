# multishell-services

Pull requests and CI runs: read, matched to branches and merged through this
machine's `gh` and `circleci`, whichever machine a project is on.

## What it leaves out

- **Only the app links it.** The `multishell` command a remote host is given
  does not, so no host can run either tool or use a login. A test in
  `multishell-packaging` holds that.
- **It asks nothing of a checkout itself.** Which repository one is, and what
  its branches are, comes from the daemon on the checkout's machine.
- **It makes no request of its own and keeps no token.** Both are the tools'.
- **A failure is a case, not a sentence.** The app words it.

## Main modules

- `services_handle`: the app's side, and the one thing that runs either tool.
- `watch`: when each project is read, at what pace.
- `github` and `circleci`: the calls each tool takes and how its answers read.
- `branch_matching`: each branch's pull request and run.
- `pull_request_writes`: merges, each sent once.
- `checkouts` and `host_clients`: what is asked of a project's machine.
- `service_order` and `readings`: what the app asks for, and what it hears.
- `stand_in`: answers in place of both tools, for `multishell debug services`.

## Read more

- [services.md](../../docs/develop/services.md): who runs the tools, and when.
- [reads.md](../../docs/design/services/reads.md): what is read, and its pace.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
