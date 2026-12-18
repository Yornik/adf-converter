# adf-converter

**Write Markdown. Post it to Jira and Confluence as real formatting.**

`adf` converts Markdown ⇄ Atlassian Document Format (ADF) for Jira and Confluence, locally, for
humans and AI agents.

[![CI](https://github.com/Yornik/adf-converter/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Yornik/adf-converter/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/Yornik/adf-converter?sort=semver)](https://github.com/Yornik/adf-converter/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**[Install](#install)** · **[Quick start](#quick-start-for-humans)** ·
**[For AI agents](#for-ai-agents)** · **[Posting](#posting-to-jira-and-confluence)** ·
**[Syntax](#supported-syntax)** · **[Exit codes](#exit-codes)** · **[Docs](docs/)**

> [!IMPORTANT]
> adf-converter is an independent, free-time hobby project. It is not affiliated with, endorsed
> by, sponsored by, or supported by Atlassian. Atlassian, Jira and Confluence are trademarks of
> Atlassian. Report problems with Jira or Confluence themselves to
> [Atlassian Support](https://support.atlassian.com/); report problems with this tool in the
> [adf-converter issue tracker](https://github.com/Yornik/adf-converter/issues).

`adf` is a single self-contained binary that converts locally: it never sends your documents
anywhere and never sees your credentials; it reads only its input and, if you pass
`--include-root DIR`, the CSV files that the Markdown names under `DIR`. Its only network access is
a [weekly update check](#update-check), which you can turn off. You post its output with `curl`,
acli or your own code.

## Why

- **Jira Cloud and Confluence Cloud store rich text as ADF JSON.** The Jira REST API v3 takes
  comments, descriptions and rich-text fields only as ADF, and Confluence's v2 API accepts pages
  and comments as ADF (`atlas_doc_format`). Plain text loses headings, lists, tables and code
  blocks, Markdown sent as plain text shows up as literal asterisks and pipes, and wiki markup
  (`h2.`, `{code}`) only works with the older Jira v2 API. `adf` converts Markdown to ADF, so
  headings, lists, tables, code blocks, panels, mentions and status lozenges arrive as real
  formatting.
- **Hand-made ADF is easy to get wrong, and Jira's error messages don't say where.** An empty
  text node, bold on inline code, a heading inside a list item or a task item without a
  `localId` all get a generic `400` error, often just `INVALID_INPUT`. `adf` checks every
  document against the vendored ADF JSON schema *and* the rules Jira enforces beyond it, repairs
  what it can, and reports anything lossy with a code and a `line:column`.
- **Atlassian has no official ADF → Markdown converter.** Reading a ticket into a diff, a review
  or an LLM prompt means wading through deeply nested JSON. `adf convert --from adf` turns
  issues, comments and Confluence pages back into Markdown.

## Install

### From source (recommended)

This is the easiest way: one command installs `adf`, and the same command updates it. There is no
zip to unpack, no `PATH` to set up, and no macOS quarantine or Windows SmartScreen warning,
because the binary is built on your machine.

With Rust 1.100 or later ([rustup](https://rustup.rs/) installs it):

```sh
cargo install --git https://github.com/Yornik/adf-converter --locked adf-converter
adf --version
```

This builds the newest commit on `main` and installs `adf` into `~/.cargo/bin`, which rustup puts
on your `PATH`. Add `--tag vX.Y.Z` to build a specific release instead.

### Release archive (no Rust needed)

Every [release](https://github.com/Yornik/adf-converter/releases) has one zip per platform plus a
`SHA256SUMS` file:

| Platform | Target |
|---|---|
| macOS, Apple silicon | `aarch64-apple-darwin` |
| macOS, Intel | `x86_64-apple-darwin` |
| Linux x86_64 (static, any distribution) | `x86_64-unknown-linux-musl` |
| Linux ARM64 (static, any distribution) | `aarch64-unknown-linux-musl` |
| Windows x64 | `x86_64-pc-windows-msvc` |
| Windows ARM64 | `aarch64-pc-windows-msvc` |

Each zip `adf-converter-vX.Y.Z-<target>.zip` holds one directory with the `adf` binary (`adf.exe`
on Windows), this README, the licences, `docs/`, the agent skill in `skills/markdown-to-adf/` and
shell completions in `completions/`.

macOS and Linux, using the [GitHub CLI](https://cli.github.com/) in an empty directory:

```sh
target=aarch64-apple-darwin        # pick yours from the table above
gh release download -R Yornik/adf-converter -p "adf-converter-v*-$target.zip" -p SHA256SUMS
shasum -a 256 -c SHA256SUMS --ignore-missing     # Linux: sha256sum -c SHA256SUMS --ignore-missing
unzip -q adf-converter-v*-"$target".zip
mkdir -p ~/.local/bin && cp adf-converter-v*-"$target"/adf ~/.local/bin/
adf --version                      # ~/.local/bin must be on your PATH
```

Windows (PowerShell):

```powershell
gh release download -R Yornik/adf-converter -p "adf-converter-v*-x86_64-pc-windows-msvc.zip" -p SHA256SUMS
Get-FileHash adf-converter-v*-x86_64-pc-windows-msvc.zip -Algorithm SHA256   # compare with SHA256SUMS
Expand-Archive adf-converter-v*-x86_64-pc-windows-msvc.zip -DestinationPath .
# Move adf.exe from the extracted directory into a folder on your PATH, then:
adf --version
```

- **macOS quarantine.** The binaries are not signed or notarized. If you downloaded the zip with a
  browser, Gatekeeper blocks the binary. After checking the checksum, remove the quarantine flag
  with `xattr -d com.apple.quarantine ~/.local/bin/adf`. Files downloaded with `gh` or `curl` are
  not quarantined.
- **Windows SmartScreen.** `adf.exe` is not code-signed, so Windows may say "Windows protected your
  PC" for a browser download. After checking the checksum, choose **More info → Run anyway**, or
  run `Unblock-File .\adf.exe`.


### Update

- **From source:** run the install command again. Cargo rebuilds `adf` when `main` has new
  commits; add `--force` to rebuild in any case. With `--tag`, give the new tag.
- **Release archive:** download the new zip as above, check it with `SHA256SUMS`, and copy the new
  `adf` over the old one.
- **The agent skill:** a copy of `skills/markdown-to-adf/` does not update itself, so refresh it
  too. For Claude Code:

  ```sh
  tmp=$(mktemp -d) && git clone -q --depth 1 https://github.com/Yornik/adf-converter "$tmp" &&
    rsync -a --delete "$tmp/skills/markdown-to-adf/" ~/.claude/skills/markdown-to-adf/
  ```

Check the result with `adf --version`. The [changelog](CHANGELOG.md) lists what changed.

### Update check

About once a week, `adf` checks whether a newer release exists, and if so prints one notice on
stderr after its normal output. On a terminal it is one line (`info` in cyan):

```text
info[I_UPDATE_AVAILABLE]: adf 0.9.0 is available (this is 0.8.0) (hint: update with: cargo install --git https://github.com/Yornik/adf-converter --locked adf-converter, or the release zip from https://github.com/Yornik/adf-converter/releases. Turn this check off with --disable-update-check or ADF_DISABLE_UPDATE_CHECK=1. Agents: tell the user; the user updates adf, not the agent)
```

When stderr is not a terminal it is a JSON line instead, so agents see it too (the full line is in
the [CLI contract](docs/cli-contract.md#update-check)). It works the same for release zips and source builds. The
notice never changes stdout, output files or the exit code, and `-q` hides it. To update, run the
`cargo install` command above again, or download the new zip.

- **How:** when the last check is more than 7 days old, `adf` runs `curl` (if it is installed) to
  fetch
  [`.release-please-manifest.json`](https://raw.githubusercontent.com/Yornik/adf-converter/main/.release-please-manifest.json)
  from `raw.githubusercontent.com`, with a 2-second limit, while your command runs.
- **Cache:** the newest version is cached for 7 days in `update-check.json`, in
  `$XDG_CACHE_HOME/adf/` if that is set, else `~/Library/Caches/adf/` on macOS,
  `%LOCALAPPDATA%\adf\` on Windows and `~/.cache/adf/` on Linux. Delete the file to check again.
- **Failures are silent:** no `curl`, no network or a bad answer give no message and no other exit
  code; `adf` tries again a day later.
- **Timing:** the manifest on `main` changes when a release is merged, a few minutes before the
  release zips are published, so the notice may appear a few minutes before the zip exists.

> [!NOTE]
> **Privacy:** about once a week, GitHub sees your IP address and that you asked for this file.
> `adf` sends nothing else: no documents, file names, options or credentials. To avoid the
> request, run `adf` with `--disable-update-check`, or set `ADF_DISABLE_UPDATE_CHECK=1` in your
> environment. The check is off automatically when the `CI` environment variable is set (as in
> GitHub Actions and most CI systems).

## Quick start for humans

`adf --help` and `adf <command> --help` list every option; the full interface is in
[docs/cli-contract.md](docs/cli-contract.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/help-dark.svg">
  <img alt="Terminal running adf --help: the usage line and the commands convert, validate, capabilities, examples, schema, explain, completions, version and help"
       src="docs/assets/help-light.svg">
</picture>

### Markdown → ADF

```sh
# Pretty JSON on a terminal, compact JSON in pipes and files.
adf convert notes.md

# A ready-to-post Jira comment body, written atomically (nothing is written if it fails).
adf convert notes.md -e jira-comment -o comment.json

# From the clipboard (macOS; on Linux use wl-paste/wl-copy or xclip).
pbpaste | adf convert - -e jira-comment | pbcopy
```

### ADF → Markdown

```sh
# A bare document, a Jira issue or comment, or a Confluence page body.
adf convert --from adf issue.json
adf convert --from adf issue.json --md-flavor plain    # compact, for reading and LLMs
```

### CSV and TSV tables

```sh
# CSV or TSV → a table, and a table → CSV (adf 0.3.0 or later).
adf convert data.csv --from csv -e jira-comment -o comment.json
adf convert data.tsv --from csv --delimiter tab --max-rows 25 --align-numbers -o table.json
adf convert --from adf issue.json --to csv --csv-safe -o table.csv   # --csv-safe: for spreadsheets

# Include a CSV file in the Markdown (adf 0.3.0 or later). Off unless you give a root: the
# Markdown decides what is read, so use a directory that holds only data you may publish.
printf '![Q1](adf:csv/q1.csv?delimiter=semicolon)\n' | adf convert --include-root exports -e jira-comment
```

### Check before posting

```sh
adf validate --from md notes.md     # lists the lossy steps as warnings (up to 100 per code)
adf validate comment.json           # ADF: schema + Jira rules, exit 4 if invalid
adf explain W_IMAGE_AS_LINK         # what a diagnostic code means
```

For a Markdown file with an external image, `adf validate --from md notes.md` reports one warning:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/validate-dark.svg">
  <img alt="Terminal output of adf validate: warning W_IMAGE_AS_LINK at notes.md:3:37 with a hint, then a summary of 0 errors and 1 warning"
       src="docs/assets/validate-light.svg">
</picture>

Warnings go to stderr, the result to stdout. `--strict` turns every warning into a failure
(exit 5) and writes nothing.

## For AI agents

`adf` is built to be called by agents. Its interface for scripts and agents,
[docs/cli-contract.md](docs/cli-contract.md), follows semantic versioning: new flags, codes and
JSON fields are minor changes; renames, removals and behaviour changes are breaking.

- **Use the skill.** [`skills/markdown-to-adf/`](skills/markdown-to-adf/SKILL.md) is an
  [Agent Skill](https://agentskills.io/) that teaches an agent to write Markdown, pre-flight it,
  convert it and post it safely. Copy the directory into your agent's skills directory (for
  example `~/.claude/skills/` for Claude Code). It is also included in every release zip.
- **Discover, don't guess.** `adf capabilities --json` lists the supported features, extensions,
  envelopes, exit codes, diagnostic codes and the main limits (all limits are in
  [docs/cli-contract.md](docs/cli-contract.md#limits)). `adf examples FEATURE` prints a
  Markdown → ADF pair, and `adf schema diagnostic` prints the JSON Schema of a diagnostic line.
- **Machine-readable diagnostics.** When stderr is not a terminal, every warning and error is
  one JSON object per line, with `code`, `severity`, `message`, `location` (`line`/`column`, or a
  JSON Pointer for ADF input) and an optional `hint`. Force it with `--error-format json`.
- **Exit codes mean something.** 0 is success (warnings allowed). 3, 4 and 5 mean "fix the input",
  so retrying the same command won't help. See [Exit codes](#exit-codes).
- **Never hand-write ADF.** Write Markdown and let `adf` produce the JSON; use a ```` ```adf ````
  block only for the rare node Markdown cannot express.
- **Write to a file, then post.** In `adf convert … | curl --data-binary @- …`, curl still sends a
  request (with an empty body) if `adf` fails. Use `-o FILE &&` instead, as in the recipes below.

## Posting to Jira and Confluence

`adf` only converts. These recipes use `curl` with an
[Atlassian API token](https://id.atlassian.com/manage-profile/security/api-tokens) in environment
variables that you set (`adf` itself does not read them):

```sh
export JIRA_BASE_URL=https://your-site.atlassian.net
export JIRA_EMAIL=you@example.com
read -rs JIRA_API_TOKEN && export JIRA_API_TOKEN    # paste the token; it is not echoed

# Add a comment to PROJ-123.
adf convert comment.md -e jira-comment -o comment.json &&
  curl --fail-with-body -sS -u "$JIRA_EMAIL:$JIRA_API_TOKEN" \
    -H 'Content-Type: application/json' --data-binary @comment.json \
    "$JIRA_BASE_URL/rest/api/3/issue/PROJ-123/comment"

# Replace the description of PROJ-123.
adf convert description.md -e jira-description -o description.json &&
  curl --fail-with-body -sS -X PUT -u "$JIRA_EMAIL:$JIRA_API_TOKEN" \
    -H 'Content-Type: application/json' --data-binary @description.json \
    "$JIRA_BASE_URL/rest/api/3/issue/PROJ-123"

# Read the description back as Markdown.
curl --fail-with-body -sS -u "$JIRA_EMAIL:$JIRA_API_TOKEN" -o issue.json \
    "$JIRA_BASE_URL/rest/api/3/issue/PROJ-123?fields=description" &&
  adf convert --from adf issue.json --md-flavor plain
```

The same three steps as one command each, with
[`skills/markdown-to-adf/scripts/jira.sh`](skills/markdown-to-adf/scripts/jira.sh) (needs `curl`,
`jq`, `JIRA_BASE_URL` and `JIRA_API_TOKEN`; the email comes from `JIRA_EMAIL` or from `jira me`,
[jira-cli](https://github.com/ankitpokhrel/jira-cli)):

```sh
skills/markdown-to-adf/scripts/jira.sh comment PROJ-123 comment.md
skills/markdown-to-adf/scripts/jira.sh describe PROJ-123 description.md
skills/markdown-to-adf/scripts/jira.sh read PROJ-123 --comments
```

`adf` stays a pure converter; only this script reads the token, and it passes it to curl on stdin.

[docs/posting.md](docs/posting.md) has more: updating comments, custom fields, new issues,
Confluence pages and footer comments, acli (and its `comment create` caveat), and scoped tokens.
[docs/envelopes.md](docs/envelopes.md) describes every envelope.

### Screenshots and attachments

Screenshots and attachments are references to uploaded files, not URLs. `adf` never uploads or
downloads: you upload with `curl`, find the media id, and write it as `![alt](adf:media/<id>)` for
a picture, or as `[file name](adf:attachment/<id>)` for a file (adf 0.4.0 or later; older versions
keep the text and report `W_UNKNOWN_EXTENSION`). The steps, including which of them are
undocumented, are in
[Attaching files and screenshots](docs/posting.md#attaching-files-and-screenshots).

## Supported syntax

CommonMark and GitHub Flavored Markdown, plus a few extensions for ADF-only nodes. The normative
mapping, including every repair rule, is [docs/syntax.md](docs/syntax.md).

| Markdown | ADF |
|---|---|
| `#` … `######` headings, paragraphs, hard breaks | `heading`, `paragraph`, `hardBreak` |
| `*em*`, `**strong**`, `~~strike~~`, `` `code` `` | `em`, `strong`, `strike`, `code` marks |
| `[text](url)`, `<url>`, bare `https://…` and `www.…` | `link` mark (`http`, `https`, `ftp`, `ftps`, `mailto`, `tel`, `/path`, `#anchor` only) |
| `-` / `*` / `+` and `1.` lists, nested | `bulletList`, `orderedList` (`order` always set), `listItem` |
| `- [ ]` / `- [x]` | `taskList`, `taskItem` with deterministic `localId`s |
| Fenced and indented code | `codeBlock` with `language` |
| `>` quotes, `---` rules | `blockquote`, `rule` |
| GFM tables, with column alignment | `table` with `tableHeader` cells and `alignment` marks |
| A CSV or TSV file (`--from csv`, [rules](docs/syntax.md#csv-and-tsv-tables)); the other way, `--from adf --to csv` | `table`; cell text is never read as Markdown |
| ```` ```csv ```` / ```` ```tsv ```` fence, with options such as `delimiter=semicolon` ([rules](docs/syntax.md#inline-csv-tables)) | `table`; one way (ADF → Markdown writes a GFM table) |
| `<u>`, `<sub>`, `<sup>`, `<br>` | `underline`, `subsup`, `hardBreak` |
| `<span style="color: #rrggbb">`, `<span style="background-color: #rrggbb">` | `textColor`, `backgroundColor` |
| `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` | `panel` (info, success, note, warning, error) |
| `<details><summary>Title</summary>` … `</details>` | `expand` / `nestedExpand` |
| `::: cell` … `:::` | a 1×1 `table` used as a box |
| ```` ```adf ```` with ADF JSON | spliced in after validation |
| `[@Jane Doe](adf:mention/<account-id>)` | `mention` |
| `[DONE](adf:status/green)` | `status` |
| `[2026-10-19](adf:date)` | `date` |
| `[😄](adf:emoji/:smile:)` | `emoji` |
| `[https://…](adf:card)` | `inlineCard` (smart link) |
| `![alt](url)` | a link (`W_IMAGE_AS_LINK`); `--images external` embeds by URL |
| `![alt](adf:csv/PATH?delimiter=…)` with `--include-root DIR` ([rules](docs/syntax.md#including-a-csv-file)) | `table` from a CSV file under `DIR`; off by default, one way |
| `![alt](adf:media/<uuid>?width=…&height=…)` | `mediaSingle` with a `media` of type `file`: a screenshot or image you already uploaded ([how](docs/posting.md#attaching-files-and-screenshots)) |
| `[file name](adf:attachment/<uuid>?collection=…)` | `mediaGroup` for a paragraph of only such links, `mediaInline` for a link amid text: a reference to a file you already uploaded, by name; adf 0.4.0 or later ([rules](docs/syntax.md#attached-files-adfattachment-links); not verified to render, see [posting](docs/posting.md#other-files-pdf-logs-archives)) |
| `[^1]` footnotes | superscript numbers and a list at the end (`W_FOOTNOTE_FLATTENED`) |

All extensions are on by default; `--extensions none` or `--extensions alerts,details` limits
them. ADF → Markdown writes the same syntax (except the one-way `csv` fence), so for these
constructs, converting back with `--images external` gives the same document (with the default
`--images link`, embedded external images become links; `adf:media` images and `adf:attachment`
links need no flag). Nodes Markdown cannot express become ```` ```adf ```` blocks
(`W_ADF_PASSTHROUGH`); attributes and marks it cannot express, such as column widths or
Confluence inline-comment marks, are dropped (`W_ATTR_DROPPED`).

CSV is read and written by the commands above. A ```` ```csv ```` or ```` ```tsv ```` fence inside
Markdown becomes a table (extension `csv`). A CSV file can be included in the middle of a Markdown
document with `--include-root` (see [Including a CSV file](docs/syntax.md#including-a-csv-file)).
The Agent Skill's [tables.md](skills/markdown-to-adf/references/tables.md) has recipes for
previews of big tables and for spreadsheets.

> [!NOTE]
> **Behaviour change (adf 0.3.0).** A ```` ```csv ```` fence used to stay a code block. To show
> CSV as code, use another language word such as ```` ```text ````, or turn the extension off.

## Exit codes

| Code | Meaning | Retry? |
|---|---|---|
| 0 | Success. Warnings may have been printed. | |
| 1 | Internal error (`E_INTERNAL`): a bug in `adf`. Please report it. | no |
| 2 | Usage error (`E_USAGE`). | fix the command |
| 3 | Input or I/O problem (`E_INPUT_*`, `E_RAW_ADF`, `E_OUTPUT_WRITE`). | fix the input |
| 4 | Validation failed (`E_SCHEMA`, `E_TARGET`, `E_INVARIANT`); `validate` only. | fix the document |
| 5 | Lossy conversion refused (`E_LOSSY`): `--strict`, or `--html error`. | fix the input or drop `--strict` |

`adf explain exit-codes` prints this table, and `adf explain codes` lists every diagnostic code.

## Verifying downloads

Every release has a `SHA256SUMS` file and a build provenance attestation for each zip, which
[`gh attestation verify`](https://cli.github.com/manual/gh_attestation_verify) checks.

```sh
# Checksums (run in the directory with the zip and SHA256SUMS).
shasum -a 256 -c SHA256SUMS --ignore-missing      # macOS
sha256sum -c SHA256SUMS --ignore-missing          # Linux

# Provenance: the zip was built by this repository's GitHub Actions.
gh attestation verify adf-converter-vX.Y.Z-<target>.zip --repo Yornik/adf-converter
```

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow, commit conventions and fixture rules,
and [AGENTS.md](AGENTS.md) for the rules that coding agents (and humans) follow in this
repository. `scripts/check.sh` runs the main CI checks (formatting, clippy, tests, rustdoc,
cargo-deny) locally.

## Security

`adf` treats all input as untrusted and enforces size and nesting limits. Its only network
request is the [weekly update check](#update-check) (one HTTPS GET to `raw.githubusercontent.com`
through `curl`, which sends none of your data), off with `--disable-update-check` or
`ADF_DISABLE_UPDATE_CHECK=1`. It reads no file the Markdown names unless you pass `--include-root DIR`; then the
Markdown decides which files under `DIR` are read, so `DIR` must hold only data you are willing to
publish (see [Including a CSV file](docs/syntax.md#including-a-csv-file)). To report a
vulnerability, see [SECURITY.md](SECURITY.md); please don't open a public issue.

## License

[MIT](LICENSE). The vendored ADF JSON schema (`schemas/adf/full.json`, from `@atlaskit/adf-schema`)
is licensed under Apache-2.0. Third-party licences are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Legal

adf-converter is an independent, free-time hobby project maintained by an individual. It is not
affiliated with, endorsed by, sponsored by, or supported by Atlassian. This project is not
affiliated with the author's employer. Please don't contact Atlassian Support about this tool;
open an issue in this repository instead.

Atlassian, Jira, and Confluence are trademarks or registered trademarks of Atlassian Pty Ltd
and/or its affiliates in the United States and other countries. They are used here only to
describe what this tool is compatible with. All other trademarks belong to their respective
owners.

The Atlassian Document Format (ADF) is publicly documented by Atlassian at
<https://developer.atlassian.com/cloud/jira/platform/apis/document/structure/>. This project is
an independent implementation written from that public documentation and contains no Atlassian
logos or other brand assets. `schemas/adf/full.json` is copied unmodified from
`@atlaskit/adf-schema` 57.7.18 (Copyright 2019 Atlassian Pty Ltd) under the Apache License 2.0;
see [`schemas/adf/LICENSE`](schemas/adf/LICENSE) and
[`schemas/adf/PROVENANCE`](schemas/adf/PROVENANCE). Release archives carry the same licence text
in `THIRD_PARTY_NOTICES.md`.

This software is provided "as is" under the MIT License, without warranty of any kind. Check the
generated output before posting it to a Jira or Confluence site.
