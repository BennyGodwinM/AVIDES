# Ask Claude (bring your own key)

Ask Claude is a chat window inside AVIDES that uses your own Claude. It can explain a number, find out why a design is infeasible, look up what a parameter means and where its typical values come from, and make small changes to the project for you. You pay Anthropic directly for the tokens; AVIDES has no server in the middle and never sees your key.

Open it with **Ask Claude** in the top bar or from the command bar (`Ctrl+K`, "Ask Claude"). It works in the desktop app and in the browser version.

## Connect your key

1. Create a key at [console.anthropic.com](https://console.anthropic.com/settings/keys).
2. Paste it into the window and press **Save key**.

Where the key is kept:

| Where | Storage |
|---|---|
| Windows | Windows Credential Manager |
| macOS | Keychain |
| Linux | a file in your config folder readable only by you |
| Browser | this tab's session storage (gone when the tab closes); tick **Remember on this device** to keep it in the browser's local storage, which anyone using the same browser profile can read |

The key is never written into a project file, a report, a log or the status line. **Settings > Remove key from this device** deletes it.

## What it sees

Nothing is sent until you press **Send**. Each message carries your question, the open tab, the project file (once, then only when it changes), a one-paragraph digest of the current result, and the status line. Claude then looks up more through tools as it needs it, and those results are sent too. Do not use it on a project you may not share with Anthropic.

## What it can do

| Tool | Does |
|---|---|
| `get_app_state`, `get_project`, `get_solution`, `get_constraints`, `explain_design` | Read the live design, the result, each constraint's required loading and which ones are active, and the design assistant's ranked levers |
| `lookup_symbol`, `search_docs`, `read_doc` | Search the in-app help topics (with their cited sources), the symbol table and this user guide, offline |
| `open_tab`, `run_sizing` | Show you a tab; re-solve |
| `set_parameter`, `add_constraint`, `set_constraint_enabled`, `undo_last_edit` | Edit the project. Applied at once, listed in the chat with the old and new value, and undoable with the **Undo** button (newest edit first) |
| `remove_constraint`, `run_optimizer`, `generate_report` | Destructive or long: an **Approve / Decline** card appears and nothing happens until you choose |

Edits are validated like any project file: an invalid value is rejected with a message and the project does not change. Turn on **Ask me before every edit** in Settings to approve edits too.

Each answer streams in, and the chat shows which tools ran. **Stop** cancels a running request.

## Settings

- **Model**: Haiku 5.5 (cheapest), Sonnet 5.5 (default), Opus 5.5 (most thorough), or any model id you type.
- **Effort**: how hard the model thinks (low, medium, high).
- **Spend limits**: per session and per month in US dollars (0 means none), and the most model calls one message may chain. When a limit is reached the assistant stops until you raise it. The figures are estimates from token counts at list prices; your Anthropic console has the real bill.
- **API base URL** (desktop): only for a gateway your organization runs.

## Limits

- It is a conceptual-design helper. Its answers are grounded in what the tools return, but check numbers that matter against the Report tab and the cited book.
- It can be wrong or decline a request. If it does, the chat says so.
- In the browser, `Write reports` is not available to it (use the Report tab's download buttons).

## For testers

Set `ACD_UI_ASSISTANT_MOCK=<file.json>` to answer from a script instead of the API (an array of `{"text": "...", "tools": [{"id": "t1", "name": "get_solution", "input": {}}]}`), and `ACD_UI_ASSISTANT_ASK="question"` to open the window and send a question at startup. No key or network is needed.
