---
name: classpath-surfer
description: Find Java/Kotlin dependency symbols, read bounded source, list resolved GAVs, or synchronize the classpath-surfer index for a Gradle project. Use for external API discovery, exact dependency-version lookup, implementation reading, and explicit index updates.
allowed-tools: Agent(classpath-surfer)
argument-hint: "[find|show|deps|sync] [arguments]"
---

Dispatch the **classpath-surfer** agent with the request "$ARGUMENTS".

The agent handles all four operations: `find`, `show`, `deps`, and `sync`. If the request is empty or the intended operation is unclear, ask a concise clarifying question. Never default to `sync`, because it can invoke Gradle.
