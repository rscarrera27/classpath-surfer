---
name: classpath-surfer
description: Search Gradle Java/Kotlin dependency symbols, read source, check resolved versions, or refresh the index. Use after changing dependencies and when indexed results may be outdated.
allowed-tools: Agent(classpath-surfer)
argument-hint: "[find|show|sync] [arguments]"
---

Delegate "$ARGUMENTS" to the **classpath-surfer** agent. Include the Gradle project root, the intended module and configuration, and any constraints on running Gradle. Ask for clarification if the goal is unclear.

Use `find '*.Gson#fromJson'` to search parameter-free FQNs. Each TSV row has eight fields in order, `gav`, `symbol`, `kind`, `signature`, `classpaths`, `jar`, `source_jar`, `source_path`. Use `awk -F '\t'` for column selection or read the flat JSON `results[]` array. Pass the first two fields to `show <GAV> <FQN_OR_SYMBOL>`, quoting the symbol. Preserve `--classpath` for scoped requests. Only `find` accepts globs. Use `--lines START:END` for a specific source range.

After editing dependencies, request a sync for each affected build before the next lookup or handoff. Tell the agent about recent edits, branch switches, or unexpected results even if no warning appeared.

Relay the selected dependency version, relevant source or symbols, and any unresolved classpaths or remaining freshness concerns.
