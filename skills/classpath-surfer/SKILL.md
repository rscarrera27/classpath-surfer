---
name: classpath-surfer
description: Find Java/Kotlin dependency symbols, read source, list resolved GAVs, or sync the Gradle index. Use after adding, removing, or updating Gradle dependencies, including version catalog and lockfile edits.
allowed-tools: Agent(classpath-surfer)
argument-hint: "[find|show|deps|sync] [arguments]"
---

After changing Gradle dependencies or exported configurations, dispatch the **classpath-surfer** agent with `sync` for each affected build before the next lookup or finishing the task. Batch related edits and sync once even without a warning. Report any resolution failures.

For other requests, dispatch the **classpath-surfer** agent with "$ARGUMENTS". Ask for clarification if the operation is unclear. For read-only lookups, return query results with any freshness warning. Do not trigger Gradle solely because of a warning.
