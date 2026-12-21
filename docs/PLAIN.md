# Toolpack in plain language

A coding agent reads text before it answers. That text is counted in tokens. A token is a small piece of text. More tokens means the agent has more to read.

Toolpack is a local helper. It sits between the agent and GitHub, or between the agent and your project folder. It tries to hand back the part that answers the question, instead of the whole pile.

## A simple picture

A GitHub issue is like a long letter. Often the agent only needs the subject line: the number, the title, and the link. Toolpack can return those subject lines first. If one letter still matters, the agent can ask for that one letter.

The same idea applies to a project folder. The agent can ask what changed, which file defines a function, or who last edited a line, without reading every file.

## What the measurements showed

These counts are response text only. They are not a bill, and they are not a promise that every task gets cheaper.

| What was measured | Without Toolpack | With Toolpack | What happened |
| --- | ---: | ---: | --- |
| 50 open issues from rust-lang/rust, then five full issues | 105,659 | 12,237 | The shorter list was much smaller. |
| A 20-commit history in this repository | 1,616 | 900 | The compact history was smaller. |
| Five short coding questions on a tiny practice project | 190 | 327 | Toolpack used more text. The five facts were still present. |

The short-question result matters. If the ordinary answer is already two lines, Toolpack's labeled reply can be longer. Use Toolpack when the original answer is large, or when you want a checked, bounded reply. Use the ordinary command when the answer is already short and you only need that text. Current source returns that ordinary text when the Toolpack result is complete and the ordinary text is smaller. The 190 and 327 counts above are the earlier recording.

The coding-agent check was one agent on one practice project. No outside model service was available, so this is not a comparison of many models.

## What Toolpack will not do

- It does not write to GitHub or change your files.
- It does not open `.env` files or private keys.
- It does not run arbitrary shell commands.
- It does not shrink a reply by dropping a fact the question still needs. If a reply is cut short, the tool says so.

Start with the [browser guide](https://abinavmoto.github.io/BotMR-Toolpack/) or the [README](../README.md).
