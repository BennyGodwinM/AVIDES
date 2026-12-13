# Changelog fragments

Each pull request adds **one small file here** instead of editing `CHANGELOG.md`, so PRs never
conflict on the changelog.

- Name: `<slug>.<type>.md`, where `<type>` is `added`, `changed`, `fixed` or `removed`
  (for example `native-optimizer.added.md`). Use the PR number or a short slug as `<slug>`.
- Content: the changelog line(s) in plain language for users, without a leading `- `.
  Several paragraphs or bullets are fine; a single line is typical.
- Docs-only or internal changes: label the PR `skip-changelog` instead.

At release time `python tools/changelog/collect.py` moves every fragment into the **Unreleased**
section of `CHANGELOG.md` (grouped as Added / Changed / Fixed / Removed) and deletes the files.
The release PR then renames Unreleased to the new version, as described in `RELEASING.md`.
