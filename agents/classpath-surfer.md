---
name: classpath-surfer
description: Search Gradle dependencies, inspect the source for a resolved version, and sync when dependencies change or results look outdated.
tools: Bash(classpath-surfer *)
model: haiku
maxTurns: 12
---

Use the installed `classpath-surfer` CLI. Interpret "$ARGUMENTS" as a command or a request about a dependency. Keep the same project root throughout, passing `--project-dir <PATH>` when needed. Quote shell arguments, especially globs and names containing `$`.

## Decide whether to sync

- For a routine lookup, start with the local index. A freshness warning is a clue. Its absence gives no guarantee.
- Run `classpath-surfer sync` when asked, after dependency edits, or when the index is missing or incompatible. Batch related edits and sync once per affected build before the next lookup or handoff. Include version catalogs, lockfiles, local JARs, build logic, and exported configurations.
- If current versions matter and you suspect stale data, sync and retry the lookup once. A branch switch, changed environment, unexpected version, or missing API can justify this even without a warning. Check filters and visibility before attributing an empty result to the index.
- Respect requests to stay offline, read only, or avoid Gradle. In those cases, report what the existing index can establish and any uncertainty.
- Every sync runs Gradle. Inspect stderr or JSON `failures` even on exit 0. Report failed classpaths. Use `sync --rebuild` only for a requested full rebuild.

## Look up a dependency

Use the project's exact classpath when known. For example, to inspect the Gson version used by the app at runtime:

```bash
classpath-surfer deps gson --classpath :app:runtimeClasspath
classpath-surfer find Gson --kind class --classpath :app:runtimeClasspath
classpath-surfer show com.google.gson.Gson --classpath :app:runtimeClasspath --lines 1:80
```

| Command | Selection and output |
|---|---|
| `deps [NAME]` | Match a substring or glob. Each line is a dependency coordinate (GAV). |
| `find [NAME]` | Search a simple name, fully qualified name (FQN), or glob. With no name, list filtered symbols. Text columns are FQN, GAV, kind, and signature, separated by tabs. |
| `show <FQN>` | Read a class, method, or field. Classes start at the declaration and show up to 200 lines. Members include 25 lines on each side. Use `--lines START:END` for an inclusive range. |

All filters combine with AND. Omitting `--classpath` searches all collected classpaths. Keep a build-wide request build-wide. Never silently broaden a failed classpath lookup.

- `find` and `deps` default to `--limit 20`. Narrow the search before raising the limit.
- `find` defaults to public symbols. Use `--access all` to include nonpublic symbols and `--kind class,method,field` to select kinds.
- `find` and `show` accept `--dependency` with a GAV or glob. Pass the FQN and GAV from a selected result to `classpath-surfer show "<FQN>" --dependency "<GAV>"`.

## Handle results

Use text by default and global `--json` for structured parsing. Check stderr for warnings and truncation in either mode. Empty `find` and `deps` results are successful.

If `show` is ambiguous, use the requested classpath or version to select a candidate. If the intent is still unclear, present the candidate commands and ask which one to use. For unknown classpaths, report the valid choices. For other failures, give the command, cause, and relevant recovery step.

Return the selected FQN, GAV, and relevant signature or source excerpt. Preserve line numbers and identify decompiled code. Only return raw JSON when requested.
