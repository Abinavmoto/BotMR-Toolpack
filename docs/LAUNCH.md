# Alpha launch copy

Use the release link only after the alpha and its platform downloads are public.
These are drafts for the maintainer's account; they have not been posted.

## Short X post

Why send every issue body to a coding agent just to scan titles?

I built BotMR Toolpack in Rust. On 12 synthetic GitHub records, the list went from 4,397 to 1,541 tokens. All 12 stayed in order.

Run `toolpack demo` offline or try it in your browser.

https://abinavmoto.github.io/BotMR-Toolpack/

## Follow-up with the measurement

The included synthetic example:

- Raw records: 4,397 tokens
- Checked list: 1,541
- List + one full issue: 1,938

All 12 records stay in order. A body-only marker appears only when the detail
tool is called.

These are `o200k_base` payload measurements on demo data. Real agent quality and
total bills need separate testing. The fixture and measurement script are in
the repo so anyone can reproduce it.

## What to ask early testers

Try the bundled fixture first, then one repository you know. Tell us:

1. Which client/version and OS did you use?
2. Did it connect, discover both tools, and complete your actual task?
3. Did the task need issue bodies or comment threads?
4. What made installation or use confusing?

Use the repository's bug/use-case forms with a synthetic or sanitized example.
The first target is five independent developers completing the first run and
at least some using it again. This is a learning target, not an existing user
count or forecast.

## Release links

- [Repository](https://github.com/Abinavmoto/BotMR-Toolpack)
- [Downloads](https://github.com/Abinavmoto/BotMR-Toolpack/releases)
- [Install](INSTALL.md)
- [Agent setup](AGENT_INTEGRATION.md)
- [Evidence and limits](EVALUATION.md)
- [Feedback](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose)
