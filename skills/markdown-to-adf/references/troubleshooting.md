# Troubleshooting: diagnostic codes and fixes

Every diagnostic has a stable `code`. Errors (`E_…`) stop the command with the exit code shown;
warnings (`W_…`) describe something that was repaired or lost, and the command still succeeds
(exit 0), unless `--strict` is set (exit 5). Info notices (`I_…`) are about `adf` itself, never
change the exit code, and need no fix to the input ([Info](#info)). `adf explain <CODE>` prints the same information for
the installed version, and `adf explain codes` lists all codes.

Locations: Markdown and CSV input have `line` and `column` (1-based); ADF input has a JSON `pointer` such
as `/body/content/2`; invalid UTF-8 has a `byte_offset`. In a Confluence body the document is a
JSON string, so in `/value/content/0` the part after `/value` points into the parsed string
(`jq '.value | fromjson | .content[0]'`).

At most 100 diagnostics of each code are listed. The rest of a code are counted in one more
diagnostic of that code without a location ("150 more E_SCHEMA errors were not listed"): fix the
listed problems and run again.

## Exit codes

| Exit | Meaning | Retry? | What to do |
|---|---|---|---|
| 0 | Success; warnings may have been printed | | Read the warnings |
| 1 | Internal error (`E_INTERNAL`) | no | A bug in `adf`; see below |
| 2 | Usage error (`E_USAGE`) | after fixing the command | Check `adf <command> --help` |
| 3 | Input or I/O problem | no | Fix the input file, path or permissions |
| 4 | Validation failed (`validate` only) | no | Regenerate the ADF from Markdown |
| 5 | Lossy conversion refused (`E_LOSSY`) | no | Fix the Markdown, or drop `--strict` if the user accepts the loss |

## Errors

| Code | Exit | Meaning | Fix |
|---|---|---|---|
| `E_INTERNAL` | 1 | A bug in `adf`. Its own output failed its self-check, or it crashed. | Don't retry. Simplify the construct near the reported location, and tell the user; a minimal invented input reproducing it belongs in a bug report. |
| `E_USAGE` | 2 | Invalid command line. | Common causes: no subcommand (`adf file.md` instead of `adf convert file.md`), `-e` together with `--from adf`, `-e jira-field` without `--field`, `--field` where it selects nothing (Markdown without `-e jira-field`, or ADF input without a `fields` object), an unknown `--extensions` name, a CSV flag where it means nothing (`--delimiter` needs `--from csv` or `--to csv`; `--no-header`, `--max-rows` and `--align-numbers` need `--from csv`; `--table` and `--csv-safe` need `--to csv`), `--to csv` without `--from adf`, or `-e` with `--to csv`. |
| `E_INPUT_READ` | 3 | The input file or stdin could not be read. | Check the path and permissions. Pass `-` to read stdin. |
| `E_INPUT_ENCODING` | 3 | The input is not valid UTF-8; `byte_offset` points at the first bad byte. | Save the file as UTF-8 (for example `iconv -f WINDOWS-1252 -t UTF-8 in.md > out.md`). |
| `E_INPUT_TOO_LARGE` | 3 | The input is larger than 1 MiB of Markdown or 4 MiB of ADF, the output would pass 64 MiB, or a CSV file would make a table of more than 100,000 cells, or its tables would have more than 100,000 cells in total (short rows are padded to the header width, so a wide header with many short rows counts fully). With `--from adf`: the Markdown would be larger than 64 MiB (deeply nested lists or quotes indent every line), or `--md-flavor plain` would need more than 100,000 empty cells to keep merged table cells aligned. With `--to csv`: the table would have more than 100,000 cells. | Split the content; Jira would reject a body that large anyway. Attach big logs and data tables as files, and post a preview (`--from csv --max-rows 25`). For merged cells, use `--md-flavor roundtrip`. |
| `E_INPUT_TOO_DEEP` | 3 | Lists, quotes, boxes or expands nest deeper than 64 levels (for ADF input: the JSON nests deeper than 512 levels). | Flatten the structure. |
| `E_INPUT_JSON` | 3 | `--from adf` input is not valid JSON. `adf validate` reads input that starts with `{` as JSON unless you pass `--from md`. | Make sure the file is the API's response body, not an empty file or an HTML error page; fetch with `curl --fail-with-body -o FILE`. For Markdown that starts with `{` (such as `{code}`), use `adf validate --from md`. |
| `E_INPUT_NOT_ADF` | 3 | The JSON is not an ADF document or a known envelope around one. | Fetch the field (`?fields=description`), pass `--field NAME` for custom fields, pick one item from list responses (`jq '.comments[0]'`), and request Confluence pages with `?body-format=atlas_doc_format`. A `null` field is empty: there is nothing to convert. |
| `E_RAW_ADF` | 3 | An ```` ```adf ```` block is not valid JSON, or not valid ADF where it is placed. | Fix the JSON, use a block node (not an inline node) that is allowed in that container, or replace the block with Markdown. Give every task and decision node a `localId` that no other ```` ```adf ```` block uses. The location points at the fence. |
| `E_OUTPUT_WRITE` | 3 | The `-o` file could not be written. | Check that the directory exists and is writable, and that there is disk space. Nothing was written. |
| `E_INPUT_CSV` | 3 | `--from csv`, or a ```` ```csv ```` / ```` ```tsv ```` fence in Markdown: a quoted field is never closed (the location is its opening quote), or the file or fence body has no rows. | Close the quote or remove the stray `"` that starts a field (a quote in the middle of a field is fine). If every row is one wide column or the quote is not where you expect, the delimiter is wrong: pass `--delimiter semicolon` or `tab` (a fence: `delimiter=semicolon`; never detected). In a fence the location is the Markdown line, and the message counts lines from the first CSV line. A fence with no rows: put the CSV between the fences. |
| `E_CSV_OPTION` | 3 | An `adf:csv` include (or a `csv` fence) has an unknown, repeated or invalid option; the message names it. | Allowed keys: `delimiter` (`comma`, `tab`, `semicolon`, `pipe` or one character), `header` (`true`/`false`), `max-rows` (a whole number of at least 1), `align` (`numbers`/`none`), each at most once. In a `csv` fence the options are separate words (`csv delimiter=tab header=false`, no quotes, no percent-encoding); in an `adf:csv` include they are a query (`?delimiter=tab&header=false`), and `&`, `=` and `%` inside a value are percent-encoded. |
| `E_INCLUDE` | 3 | An `![alt](adf:csv/PATH)` include was refused or failed: an invalid PATH (empty, absolute, `..`, `.`, `//`, a backslash, `:`, a control character, bad `%`-encoding), a file that resolves outside `--include-root` (a symbolic link out of it), something that is not a regular file, a missing or unreadable file or root, or more than 16 includes / 4 MiB per document. The message names the rule and the PATH as written. Nothing is written. | Use a relative path with `/` to a regular file inside the root. Do not work around a refusal (no copying the file somewhere else on the user's behalf, no wider root). Too large: a file over 1 MiB is `E_INPUT_TOO_LARGE`; cut it first. |
| `E_INPUT_NO_TABLE` | 3 | `--to csv`: the document has no table, or fewer than `--table N`. The message says how many tables there are. | Pick a number in range, or check that you fetched the right content (`adf convert --from adf FILE` shows it as Markdown). |
| `E_SCHEMA` | 4 | The ADF document does not match the ADF JSON schema, for example an empty text node, or bold on inline code; `pointer` shows where. | Don't patch the JSON. Regenerate it from Markdown with `adf convert`, or convert it to Markdown (`--from adf`) and back. |
| `E_TARGET` | 4 | The document uses a node, mark or attribute the target product does not accept (for example `fontSize`, layouts or extensions in Jira). | Remove the construct, or check that `-t`/`-e` match where you post. Regenerate from Markdown. |
| `E_INVARIANT` | 4 | The document breaks a rule Jira or Confluence enforce beyond the schema: a list item that starts with something other than a paragraph, code block or image (for example a nested list), duplicate task `localId`s, a ragged table, an empty `marks` array, or a link, smart link or external image URL that is not allowed. | Regenerate from Markdown; `adf convert` always produces documents that satisfy these rules. |
| `E_LOSSY` | 5 | `--strict` is set (or `--html error`) and the conversion would lose something. | Read the warnings reported with it and fix the Markdown so they go away. Drop `--strict` only if the user accepts the loss. |

## Warnings: Markdown → ADF

| Code | Meaning | Fix |
|---|---|---|
| `W_MARK_DROPPED` | Formatting ADF doesn't allow there was dropped: bold, italic or strike on inline code when no other text inside the same formatting keeps it (`` **`x`** ``; `` **a `x` b** `` is fine: the words stay bold, the code is plain, and there is no warning), any formatting around a mention, status, date, emoji or card, or `<sup>` inside `<sub>` (text is one or the other). With `--images external` and for `adf:media` images, also the title of an image or a link around it (ADF media has neither). An `adf:attachment` link carries no formatting either. | Remove the formatting around the code span or extension (`` **`x`** `` → `` `x` ``), or format the surrounding words instead (`` **the `x` flag** ``). Write an image's link or title as text next to it. |
| `W_HEADING_DEMOTED` | A heading inside a list item or quote became a bold paragraph. | Move the heading out of the list or quote, or write **bold** text on purpose. |
| `W_BLOCK_HOISTED` | A block was moved out of a container that cannot hold it, such as a table, rule, quote or alert in a list, a rule or table in a quote, or a table in a box cell. The container is split around it; an alert still becomes a panel. Also an image moved out of an `adf:` label or a task item (images stay in other lists, quotes, panels and cells, and split a paragraph without a warning). | End the list or quote before the block, then continue it after. Keep tables at the top level or in `<details>`. |
| `W_BLOCK_FLATTENED` | A nested container was merged: a quote in a quote, an alert in a quote, `<details>` where an expand cannot go, or a nested `::: cell`. | Avoid nested quotes; put alerts and `<details>` at the top level, in `<details>` or in a box cell; don't nest boxes. |
| `W_HTML_AS_TEXT` | HTML without an ADF equivalent was kept as literal text. | Use Markdown or a supported tag (see [syntax.md](syntax.md#inline-html)). Escape a literal `<` as `\<`. Use `--html drop` to remove HTML instead. |
| `W_HTML_DROPPED` | HTML was removed because of `--html drop` (with their content for `<script>` and `<style>`), or an unrecognised tag such as `<code>` or `<img>` was removed from a `<summary>`, whose title is plain text. | Expected with that option. Rewrite as Markdown if the content matters; write `<summary>` titles as plain text. |
| `W_IMAGE_AS_LINK` | An image became a link, because ADF images need media uploaded to Jira or Confluence. | Usually fine for new content. `--images external` embeds by URL instead (rendering not guaranteed); otherwise attach the file in Jira. When you post back Markdown from `adf convert --from adf`, always use `--images external`: there the warning means an embedded image is about to become a link. |
| `W_IMAGE_DROPPED` | An image was removed because of `--images drop`. | Expected with that option. It also removes `adf:media` file images and `adf:attachment` links; `--images link` and `--images external` do not affect those. |
| `W_UNSAFE_URL` | A link target is not an allowed URL and became plain text. | Use an absolute `https://` URL, `ftp(s)://`, `mailto:`, `tel:`, `/path` or `#anchor`. Relative paths (`docs/x.md`), `javascript:`, `data:`, `//host` and `/\host` are never linked. |
| `W_CONTROL_CHAR` | Control characters were removed from text, or from a title, code block language, `<summary>`, alt text or `adf:` label. With `--from adf`, carriage returns (Windows line endings) in text or code were written as line breaks. | Usually terminal colour codes or pasted binary. Strip them from the source (for example, rerun the command that produced the log with colours off). |
| `W_TABLE_CELL_DROPPED` | A table row had more cells than the header; the extra cells were dropped. | Add header columns or remove cells. Write a literal pipe as `\|`, also inside code spans. |
| `W_FOOTNOTE_FLATTENED` | Footnotes became superscript numbers and a numbered list at the end. | Usually fine. Or put the note in parentheses in the text. |
| `W_TASK_NUMBERING_LOST` | An ordered task list (`1. [ ]`) became an unordered task list. | Use `- [ ]`, or put the numbers in the item text. |
| `W_FRONT_MATTER_DROPPED` | Leading YAML front matter (`---` … `---`) was removed; the message gives its lines. Only blocks that read as YAML count (`key: value`, indented lines, `- ` items). | Expected for files from a docs site. Check the line range: if it is content, start the document with `***` instead of `---`. Remove real front matter from the input to silence the warning. |
| `W_UNKNOWN_EXTENSION` | An `adf:` link names an unknown extension; the label was kept as text. | Use `mention`, `status`, `date`, `emoji` or `card` (`adf capabilities --json` lists them); check for typos such as `adf:mentions/`. For an uploaded file, `adf:media` only works as an image, `![alt](adf:media/<uuid>)`, and `adf:attachment` only as a link, `[name](adf:attachment/<uuid>)`; `[x](adf:media/<uuid>)` and `![x](adf:attachment/<uuid>)` are unknown. |
| `W_INVALID_EXTENSION_ARG` | An `adf:` extension has an invalid argument; the label was kept as text. | Status colours: `neutral`, `purple`, `blue`, `red`, `yellow`, `green`, and a non-empty label. Dates: label `YYYY-MM-DD`. Mentions: an account ID in the path. Cards: the label must be an allowed URL. `adf:media` images: the id must be a UUID (the media id, not the numeric attachment id); `collection` up to 64 of `A-Za-z0-9_-`; `width`/`height` integers 1 to 100000; `layout` one of `wide`, `full-width`, `center`, `wrap-right`, `wrap-left`, `align-end`, `align-start`; `size` `N%` (1 to 100) or `Npx` (1 to 100000); no unknown, repeated or empty keys. The alt text was kept. An id that is all digits (`adf:media/10042`) looks like an attachment id; the media id is a UUID, found as in [posting.md](posting.md#attaching-files-and-screenshots). `adf:attachment` links: the same id and `collection` rules, no other key (not `width`, `height`, `layout`, `size`), and a non-empty link text (the file name); the link text was kept. |
| `W_EXTENSION_DISABLED` | Extension syntax was found, but `--extensions` turned that extension off, so it was converted as plain Markdown (a ```` ```csv ```` fence stays a code block). | Leave `--extensions` at its default (`all`) or include the extension's name (`media` for `adf:media` images and `adf:attachment` links, `csv` for ```` ```csv ```` fences). |
| `W_INCLUDE_DISABLED` | An `![alt](adf:csv/PATH)` include was found but `--include-root` is not set, so nothing was read and the alt text (or the PATH) was kept. | Expected without the flag. If the user asked for the include, create a scratch directory with a copy of only that file and pass it with `--include-root` (see [tables.md](tables.md#a-csv-table-in-the-middle-of-a-document-include)); otherwise paste the table with `--from csv`. |
| `W_NODE_NOT_IN_TARGET` | Reserved; this version never reports it. Markdown converts the same for Jira and Confluence. A raw ```` ```adf ```` block with a node the target rejects fails with `E_RAW_ADF` instead. | Nothing to do. For `E_RAW_ADF`, check that `-e`/`-t` match where you post (`-e confluence` for Confluence). |
| `W_SIZE_LIMIT` | The output is larger than Jira's 32,767-character field limit and may be rejected (`CONTENT_LIMIT_EXCEEDED`). `adf validate` reports it for ADF input too. | Split it into several comments, shorten it, or attach long logs as files. |
| `W_EMPTY_DOCUMENT` | The document is empty; Jira rejects empty comment bodies. `adf validate` reports it for ADF input too. | Check that the input file isn't empty or only front matter and comments. |

## Warnings: ADF → Markdown

| Code | Meaning | Fix |
|---|---|---|
| `W_ADF_PASSTHROUGH` | A node without a Markdown equivalent was written as a ```` ```adf ```` block. | Expected in `roundtrip` mode (a file image that `adf` can express is written as an `adf:media` line instead, and a `mediaGroup` or a `mediaInline` with a file name as `adf:attachment` links; a paragraph of only inline files stays a block because it would read back as a group). A Jira code block whose language is `csv` or `tsv` is also written as a ```` ```adf ```` block, so that it is not read back as a table. Keep the block unchanged when you edit and post the Markdown back. Use `--md-flavor plain` for reading. |
| `W_ATTR_DROPPED` | Attributes or marks without a Markdown form were dropped, such as column widths, cell colours, table layout, panel icons, text alignment and indentation, or Confluence `annotation` marks (the anchors of inline comments). | Fine for reading. If you post the Markdown back, those details are lost (for inline comments, their anchors): tell the user first. |
| `W_INPUT_SCHEMA` | The input ADF doesn't match the vendored schema (often newer Jira features); it was converted anyway. | Check the output for missing content. If it keeps happening with ordinary Jira content, the `adf` version may be outdated. |

## Warnings: CSV

| Code | Meaning | Fix |
|---|---|---|
| `W_CSV_TRUNCATED` | `--from csv`: data rows beyond `--max-rows` were left out of the table ("Kept N of M data rows"; located at the first row left out). | Expected for a preview: attach the full file and say the table is a preview. Raise `--max-rows` otherwise. With `--strict` it fails (exit 5), so leave `--strict` off. |
| `W_CSV_MERGED_CELLS` | `--to csv`: a table with merged cells was written by repeating the merged cell's text in every cell it covers (one warning per table). | Expected for such tables. Tell the user that those columns hold repeated values. |

## Info

Notices about `adf` itself (`I_…`, `"severity":"info"`), never about the document. They come on
stderr after the command's output, never change the exit code, and `--strict` ignores them.

| Code | Meaning | Fix |
|---|---|---|
| `I_UPDATE_AVAILABLE` | A newer `adf` release exists: `adf 0.8.0 is available (this is 0.7.1)`. The command itself worked normally. `adf` checks GitHub at most once a week (cached), and is silent when the check fails. | Finish the task, then tell the user that a newer `adf` is available and give the update command from the hint (`cargo install --git https://github.com/Yornik/adf-converter --locked adf-converter`, or the release zip). Never run the update yourself, not even when the user agrees: the user does it. To stop the check (it sends the user's IP address to GitHub weekly), the user can pass `--disable-update-check` or set `ADF_DISABLE_UPDATE_CHECK=1`; it is off when `CI` is set. |

## HTTP errors after posting

| Response | Likely cause | Fix |
|---|---|---|
| `400` `INVALID_INPUT`, "not valid Atlassian Document Format" | Wrong envelope for the endpoint, or ADF that didn't come from `adf convert`. | `adf validate` the file `adf convert` wrote (for Confluence `body.json`, not the `jq`-wrapped request); match the envelope to the endpoint. |
| `400` "Operation value must be an Atlassian Document" | A string (Markdown, wiki markup) was sent to an ADF field. | Send `adf` output. |
| `400` "Comment body can not be empty" | An empty body, usually from piping a failed `adf` into curl. | Convert to a file with `-o`, then post with `&&`. |
| `400` "Invalid message" (Confluence) | `value` was an object, not a string. | Use `-e confluence` and don't re-encode `value`. |
| `400` `CONTENT_LIMIT_EXCEEDED` | Body too large. | See `W_SIZE_LIMIT`. |
| `400` `ATTACHMENT_VALIDATION_ERROR` | The id in an `adf:media` image or `adf:attachment` link is not the media id of a file on this issue: an attachment id, a made-up UUID or one from another issue (community-reported). | Get the media id as in [posting.md](posting.md#attaching-files-and-screenshots). |
| `401`, `403` | Wrong email or token, a scoped token on the site URL, or missing permission. | Ask the user to check the credentials and permissions. Never print the token. |
| `404` | Wrong issue key, comment ID, page ID or site, or no permission to see it. | Check the URL and IDs. |
