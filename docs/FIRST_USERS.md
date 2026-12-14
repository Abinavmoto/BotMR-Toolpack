# First-user walkthrough

The alpha serves developers maintaining AI tool responses and developers testing a stdio MCP client against GitHub data. The first useful result is a response you can inspect and a mistake the checker can detect.

## 1. Complete the bundled example

Follow [INSTALL.md](INSTALL.md), run `toolpack --version`, and run the included fixture suite. Create one optimized issue view and read its report. Record the operating system and version if any step requires guesswork.

To see why correctness checks matter, verify the deliberately broken candidate:

```sh
toolpack verify examples/issues.raw.json examples/issues.broken-url.json \
  --policy examples/issues.policy.json --json
```

Use `./toolpack` or `.\toolpack.exe` when running directly from an archive. This command should return exit code `3`: the candidate is smaller but removes a required URL. That is an expected demonstration, not an installation failure.

## 2. Try the MCP fixture

Add the offline fixture configuration from [INSTALL.md](INSTALL.md) to a stdio-capable MCP client. Confirm that the server connects and its tools appear. Ask the client to use those tools to inspect the synthetic repository data. Compare the returned IDs, URLs, status, and pagination fields with the fixture.

The scripted release smoke test checks protocol interactions against the fixture. A particular desktop client, model, or orchestration framework needs its own observed result. In feedback, name the client and version and distinguish “server connected” from “the model completed my intended task.”

If the fixture works, try a public repository you understand. Private repository testing is optional and requires your own correctly scoped GitHub credential. Toolpack does not require you to upload customer data to a hosted service.

## 3. Apply a local policy to one real response

Choose a recorded JSON response whose structure and intended task you understand. Work on a local copy, and decide which fields the task needs.

1. Create a policy with the selected array and direct fields to keep.
2. Add preservation rules for facts such as IDs, URLs, state, counts, and pagination that must remain.
3. Run `optimize` into a new directory and review both the saved original and the view.
4. Alter one required value in a copy of the view and verify that the check fails.
5. Check the downstream agent task separately. A smaller response is useful only if the task still works.

Policies apply to explicit JSON shapes. An unsupported shape, an empty unexercised preservation pattern, or an incompatible upstream schema should become a concrete fixture or issue rather than an assumption that every response can be reduced safely.

## 4. Keep it only if it helps on a second change

If the workflow is useful, save the approved fixture, policy, and expected failure case in the application's own repository. Run its suite in CI:

```sh
toolpack test path/to/suite.json --json
```

Pin the Toolpack version used by that project. Review policy updates like application changes; do not automatically accept a projection because it satisfies a token budget. Use a new report path for each run if adding `--report`.

## Feedback that helps choose the next change

[Open a use-case or bug report](https://github.com/Abinavmoto/BotMR-Toolpack/issues/new/choose) with one concrete result:

- “I reached the example but could not connect client X, version Y.”
- “This sanitized response shape does not fit the policy format.”
- “The check caught this lost field in my test fixture.”
- “I added the suite to CI and used it on another change.”
- “These steps still needed a handwritten script.”

Include versions, commands, and synthetic or sanitized data. Do not include tokens, private repository contents, or personal data in public issues. Sensitive vulnerability reporting follows [SECURITY.md](../SECURITY.md).

The initial learning goal is five independent developers trying their own response or MCP client, then evidence that at least some return on a later change. This is a decision threshold, not a forecast. Stars and impressions alone do not establish repeated use or a paid-service opportunity.
