# Agent instructions

These rules apply to everyone working on Dev Distrobox, including OpenCode.
Read [README.md](README.md) for the CLI contract, dev container setup and release flow.
Keep project rules and decisions in this repository.

## Principles

- Prioritize correctness, then simplicity, clear behavior, modularity and convenience.
- Keep the code readable for a Rust beginner. Add a module or interface when it hides
  real complexity or provides a boundary for I/O. Prefer concrete types and small functions.
- Use synchronous code and the Rust standard library by default. Prefer existing Cargo,
  Git and backend commands when they already do the job.
- Keep each rule in one place. Document public behavior with a short example and
  explain the reason for decisions that are hard to infer from the code.
- Make work repeatable from the terminal with no AI or external account.

## Rust and CLI

- Keep decisions in pure functions. Pass paths, time and process results as values.
  The I/O layer reads the environment, files and clock, runs processes and reports results.
- Use the standard library in the core. For each new crate, record why it is needed,
  choose a permissive license and lock its version in `Cargo.lock`. Keep it behind a
  narrow I/O boundary and out of the public types.
- Use the simplest Rust feature that solves the problem. Keep the core free of
  `unsafe`, custom macros, threads and `async`. If an advanced feature is needed at
  the boundary, keep it behind a small interface and explain why.
- Keep modules and types private by default. Export only what callers use. Give public
  types private fields, validate them at construction and implement `Debug`.
  Use domain names for code and use distinct types where two IDs or units could be confused.
- Return expected errors as `Result` and report them at the CLI boundary with a clear
  diagnostic and a meaningful exit status. Reserve `unwrap` and `expect` for tests
  and proven local invariants. Write data to stdout and diagnostics to stderr.

## Distrobox and development

- Route container operations through the Distrobox and Toolbx adapters. Use the
  backend CLI where it provides the operation and use its engine for the rest.
  Detect Distrobox's engine before calling it directly. Toolbx uses Podman.
  The `box code` command also uses VS Code.
- Use the project directory name to select existing containers managed by the
  selected backend. Keep container state in the backend and its engine.
- Develop in the repo's Toolbx environment. Follow the README to build the
  image and start it with Toolbx or `box`. The development image
  includes VS Code.
- Use Bash for shell commands. Run long, non-interactive commands in the foreground
  with a timeout and closed stdin. Keep interactive terminal sessions available for
  commands that intentionally open a shell.

## Tests and validation

- Start each behavior change or bug fix with a small failing test. Give it a name
  that describes the behavior, one clear scenario, fixed input and an explicit result.
- Keep unit tests independent of the network, filesystem, real clock, randomness
  and sleeps. Prefer fixed values or a small in-memory fake. Run integration checks
  separately from the default suite.
- Keep the Rust version pinned in `rust-toolchain.toml` and commit `Cargo.lock`.
  Use the same entry point as the release workflow for formatting, Clippy and tests.
- Prepare the toolchain and fetch locked dependencies as described in
  [Run checks](README.md#run-checks). Run the check twice inside the development
  container to confirm the same result.

  ```bash
  timeout 600 ./scripts/check.sh </dev/null
  ```

## Commits and releases

- Use [Conventional Commits](https://www.conventionalcommits.org/) in English and
  keep one logical change per commit. Use a short, imperative subject and an optional
  scope, for example `fix(snapshot): report unknown keys`.
- Use [SemVer](https://semver.org/). Use a patch for fixes, a minor version for
  compatible features and a major version for breaking changes once the public
  contract is stable. Mark breaking commits with `!` or a `BREAKING CHANGE:` footer.
- Follow the release flow in the README. Match the `vX.Y.Z` tag to `Cargo.toml`.
  Keep the build script usable outside GitHub and trigger the GitHub release
  automatically when a version tag on `main` is pushed.

## Before handing off a change

- [ ] Project decisions are testable without a running container.
- [ ] New runtime dependencies have a reason and stay at the I/O boundary.
- [ ] Public CLI behavior is documented and behavior changes have deterministic tests.
- [ ] The checks pass and the README and agent instructions agree with the project.
