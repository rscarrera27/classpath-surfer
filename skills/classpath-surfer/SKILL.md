---
name: classpath-surfer
description: Find Java/Kotlin dependency symbols, read source, list resolved GAVs, or sync the Gradle index. Use after adding, removing, or updating Gradle dependencies, including version catalog and lockfile edits.
allowed-tools: Agent(classpath-surfer)
argument-hint: "[find|show|deps|sync] [arguments]"
---

After changing Gradle dependencies or exported configurations, dispatch the **classpath-surfer** agent with `sync` for each affected build before the next lookup or finishing the task. Batch related edits and sync once even without a warning. Report any resolution failures.

For other requests, dispatch the **classpath-surfer** agent with "$ARGUMENTS". If you suspect outdated results or need to verify current dependencies, have the agent sync once and retry, even if there was no warning. Examples include branch switches, unexpected versions, and missing APIs. Respect explicit offline, read-only, or no-Gradle requests and relay warnings. Ask for clarification if the operation is unclear.
