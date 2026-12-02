# Piccolo

This is a pure-Rust Lua interpreter, forked from `https://github.com/kyren/piccolo`.

The main motivation of forking into `hardpointlabs`' org is threefold:

1. to take ownership of continued maintenance, which seems to have stalled upstream
2. extend test coverage. not just unit testing but differential fuzzing and other techniques to give the interpreter a good kicking. This is foundational code for InvarDB and it has to work against a wide range of pathological inputs, popular vendors with strange implementations, and common corner/edge cases. Failure can mean InvarDB becomes unusable
3. tailor the interpreter to work best with InvarDB

## Workflow

* Ensure `cargo test --workspace` and `cargo clippy` works locally without issue


## Branching Strategy

Create a new branch based on latest master for new feature development. Create a PR with a clear description of changes made once you're ready and wait for the checks to pass before merging. Direct pushes to master are blocked.

Commit subjects must follow Conventional Commits (type(scope): description), because git-cliff builds the changelog from them. Allowed types: feat, fix, perf, revert, docs, test, ci, build, chore, style, refactor, rfc. Only feat, fix, perf, revert and rfc appear in the changelog. Hidden types are still valid in commit messages. Enforced locally by .githooks/commit-msg (enable in a fresh clone with git config core.hooksPath .githooks) and in CI by the commit_messages job on PRs; GitHub merge commits are exempt.
