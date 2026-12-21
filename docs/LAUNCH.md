# Beta launch copy

Use the release link only after the beta and its platform downloads are public.
These are drafts for the maintainer's account. They have not been posted.

## Short X post

Why send 50 entire GitHub issues to a coding agent if it only needs 5?

I built BotMR Toolpack so it can skim titles first and open the ones it needs.

The new beta shows how many tokens each tool returned. Run toolpack stats.

https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.3.0-beta.1

## Follow-up with the measurement

Scanning 50 real Rust issues and opening five gave us 12,237 response tokens in brief mode. Selecting four fields by hand used 11,767.

The extra 470 tokens covered record kind, paging and checks. See the [study](TRIAGE.md) for the script and limits. A separate [GitHub tool benchmark](GITHUB_BENCHMARK.md) measures pull requests, diffs, checks and commits.

## What to ask early testers

Try the bundled fixture first, then one repository you know. Include the following in your feedback.

1. Which client/version and OS did you use?
2. Did it connect, discover the GitHub tools, and complete your actual task?
3. Did the task need issue bodies or comment threads?
4. What made installation or use confusing?

Use the repository's bug/use-case forms with a synthetic or sanitized example.
The first target is five independent developers completing the first run and
at least some using it again. This is a learning target, not an existing user
count or forecast.

## Release links

- [Repository](https://github.com/Abinavmoto/BotMR-Toolpack)
- [Downloads](https://github.com/Abinavmoto/BotMR-Toolpack/releases/tag/v0.3.0-beta.1)
- [Install](INSTALL.md)
- [Agent setup](AGENT_INTEGRATION.md)
- [Evidence and limits](EVALUATION.md)
- [Feedback](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose)
