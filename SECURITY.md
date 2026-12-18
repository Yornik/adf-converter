# Security policy

## Supported versions

Only the [latest release](https://github.com/Yornik/adf-converter/releases/latest) gets security
fixes. Please check that a problem still happens with it before reporting.

## Reporting a vulnerability

Report vulnerabilities **privately** through GitHub's private vulnerability reporting: open the
repository's **Security** tab and choose **Report a vulnerability**
(<https://github.com/Yornik/adf-converter/security/advisories/new>). Please don't open a public
issue, discussion or pull request for a vulnerability.

If that button is not available (the **Security vulnerability** link in the issue chooser leads to
the same form), ask for a private contact in a public issue that contains **no details of the
problem**: choose the **Bug report** form, set the title to `Security contact request`, write
`n/a` in every required text field, pick any target product and tick the required confirmation.
I will reply in the issue with a way to send the report privately.

Include, if you can:

- the output of `adf version --json`;
- the exact command and a minimal input that shows the problem (invented content only, never real
  Jira or Confluence data);
- what happens and what you expected, and the impact as you see it.

This is a free-time project maintained by one person, so there is no guaranteed response time. I
will acknowledge the report as soon as I can, keep you informed, and credit you in the advisory
unless you prefer not to be named.

## Scope

`adf` is a local converter. It does not handle credentials, reads no configuration files (and no
files other than its input and the update check's cache file, except the CSV files named by
`![alt](adf:csv/PATH)` under an explicit `--include-root`), and reads only the environment variables listed in
[docs/cli-contract.md](docs/cli-contract.md).

Its one outbound request is the [update check](docs/cli-contract.md#update-check): at most once a
week (once a day after a failure), it runs the external `curl` program for
`https://raw.githubusercontent.com/Yornik/adf-converter/main/.release-please-manifest.json`
(stdin closed, stderr discarded, 2-second limit). It sends nothing but that request (curl's usual
headers, no input, file names, options or credentials), so GitHub learns your IP address and that
you asked for the file. It reads only a `MAJOR.MINOR.PATCH` version from the answer, and never
prints anything else from it. Turn it off with `--disable-update-check` or
`ADF_DISABLE_UPDATE_CHECK=1`; it is off when `CI` is set. The cache is
`update-check.json` in the `adf` directory of the user's cache directory. In scope is how it handles **untrusted input**,
which is the normal case: AI agents and scripts generate the Markdown and ADF it reads.

In scope:

- crashes, panics, hangs, stack overflows or runaway memory use on any input, including input
  that gets past the size and nesting limits;
- output that is unsafe although the input was converted "successfully", for example a
  `javascript:` or other non-allowlisted URL that ends up as a link, or content from one part of
  the input leaking into another;
- writing to a path other than the one given with `-o`, or leaving a partial file behind;
- reading a file outside the directory given with `--include-root`, reading any file for
  `![alt](adf:csv/PATH)` without that flag, or leaking a path or file content into a message
  (the Markdown decides which files *under* the root are read; that is documented behaviour, see
  [Including a CSV file](docs/syntax.md#including-a-csv-file));
- the update check sending more than the documented request, making it while turned off,
  printing or acting on anything from the answer but the version, or writing anywhere but its
  cache file;
- problems in the release process: tampered or unverifiable release archives, checksums or
  attestations, and weaknesses in this repository's GitHub Actions workflows.

Out of scope:

- vulnerabilities in **Jira, Confluence or other Atlassian products**, including how they render
  ADF. Report those to Atlassian:
  <https://www.atlassian.com/trust/security/report-a-vulnerability>. This project is not
  affiliated with Atlassian.
- the `curl`, acli and other commands in the docs that *you* run to post content, and the
  credentials you use with them;
- bugs without a security impact, such as wrong formatting or a missing warning; please open a
  normal [issue](https://github.com/Yornik/adf-converter/issues) for those.
