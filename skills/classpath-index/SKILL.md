---
name: classpath-index
description: "Manage the classpath-surfer symbol index: init, refresh, check status, clean, or diagnose version issues."
allowed-tools: Bash(classpath-surfer *), Read
argument-hint: "[action: init|refresh|status|clean|diagnose]"
disable-model-invocation: true
---

Determine the action from "$ARGUMENTS" (default: `refresh`):

- **init**: `classpath-surfer index init`
- **refresh**: `classpath-surfer index refresh`
- **status**: `classpath-surfer index status --agentic`
- **clean**: `classpath-surfer index clean`
- **diagnose**: Check CLI/plugin version compatibility:
  1. Run `classpath-surfer --version` to get the installed CLI version.
  2. Read `.claude-plugin/plugin.json` and extract the `"version"` field.
  3. Compare the two: if the major.minor versions differ, report the mismatch and suggest updating the CLI (`cargo install classpath-surfer`) or the plugin (`/plugin install classpath-surfer`).
  4. If they match, report that versions are compatible.

Check the index format separately from CLI/plugin compatibility. When `has_index` is true, compare `index_version` with `required_index_version`. A missing or different version requires one full rebuild with `classpath-surfer index refresh`. The same command handles `INDEX_OUTDATED` and `INDEX_STALE`. Reserve `--force` for explicit full rebuilds.

After the action completes, run `classpath-surfer index status --agentic` (unless the action was `clean` or `diagnose`) and report the result to the user.
