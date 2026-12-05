# Privacy

Kavverna connects to the network only when you press Download for a speech model, or when you
switch updates on. The model comes from Hugging Face (huggingface.co, which hands it over from its
own download servers), over HTTPS only, and is verified by checksum. There is no telemetry and no
account.

## Updates

Updates are off by default, and while they are off Kavverna sends no request at all, not even at
start-up. They are offered only to a pacman install of the package. Switched on, Kavverna asks
`github.com/novasvilla/kavverna/releases/latest` once a day, and when you press Check now, which
release is the newest, following the redirect rather than calling the GitHub API, with no account
and a plain User-Agent. A newer release is downloaded over HTTPS together with the package of the version
running now, and both are kept under `$XDG_CACHE_HOME/kavverna/updates/` only if their signatures
match the key built into Kavverna. Nothing is installed until you press Restart to update and give
the administrator password; the install verifies both packages again as root before pacman runs,
and keeps the running version's package in `/var/cache/kavverna/rollback/` to go back to.
The versions that failed to start and the time of the last check are kept in
`$XDG_STATE_HOME/kavverna/updates.json`.

## Speech models

A model is fetched only when you press Download beside it in the dictation settings, never at
start-up and never on its own. It comes from Hugging Face over HTTPS only, and the file is kept
only if its SHA-256 matches the one written into Kavverna; a download that does not match is
deleted. The first model you download brings the small voice detection model with it, from the
same place. The one HTTP client in the binary is linked by the dictation crate alone, which
`cargo tree -i ureq` shows.

Speech is recognised on this machine, on a graphics card or the processor. The audio is held in
memory for the length of one dictation and is never written to disk or sent anywhere.

## The AI agents utility and Claude Code

While the panel is open, the AI agents utility can ask the Claude Code installed for your user
how much of its allowance is used, at most once a minute and less often after a failure. It
starts `claude` with no tools, no MCP servers, no hooks and no saved session, sends it the same
request `/usage` makes, and stops it as soon as it answers. Claude Code then contacts Anthropic
with its own sign-in, exactly as when you type `/usage`. No prompt is sent, so no model runs.

Kavverna makes no network request for this and reads no credential. It removes Claude session
markers and `ANTHROPIC_` variables from the environment it passes, so the sign-in used is the
one Claude Code keeps, and carries over the telemetry opt-outs and proxy settings you keep in
Claude Code's `settings.json`. From the answer it keeps only the percentages, reset times, the
model a cap applies to and that cap's share of the weekly limit, in memory. Account, plan and
spending details in the same answer are discarded and never logged.

When the AI agents utility is not installed, Kavverna never starts Claude Code. When Claude Code
cannot be asked, its allowance is read from files on this machine only: Kavverna's own status
line record, or the copy the `claude-statusbar` tool leaves in
`$XDG_CACHE_HOME/claude-statusbar/last_stdin.json`, of which only the rate limit windows are
read.

## What is stored, and where

| What | Where | Who can read it |
|---|---|---|
| Clipboard entries | `$XDG_DATA_HOME/kavverna/clipboard.db` | your user only, `0600` |
| Copied images | `$XDG_DATA_HOME/kavverna/clipboard-images/` | your user only, `0700` |
| The shelf | `$XDG_DATA_HOME/kavverna/shelf/` | your user only, `0700` |
| Settings | `$XDG_CONFIG_HOME/kavverna/settings.json` | your user only, `0600` |
| Speech models | `$XDG_DATA_HOME/kavverna/models/` | your user only, `0700` |

The shelf stores local files by path, never by copy. Only content with no file behind it, an
image dragged out of a browser or a snippet of dropped text, is written there, and taking an
item off the shelf deletes what the shelf itself wrote. A dropped web address is kept as text
and never fetched.

On a normal machine `$XDG_DATA_HOME` is `~/.local/share` and `$XDG_CONFIG_HOME` is `~/.config`.

## What is never stored

- **Anything an application marks as a secret.** A password manager offers the mime type
  `x-kde-passwordManagerHint` beside the secret. Kavverna sees that on the offer and never
  reads the content, so it does not reach the process, let alone the disk.
- **Text shaped like a secret,** while the setting for it is on. Five shapes: a string with no
  spaces mixing letters, digits and symbols; one containing a word like password or token; a
  JSON web token, recognised by its three dotted parts rather than by length, since those run
  past what the general rule covers; a key block, recognised by its `-----BEGIN` line, since it
  is mostly line breaks and the general rule rejects anything with one; and a URL of any scheme
  carrying a user name or password, which is what a connection string is.
- **Anything at all, with both history and link cleaning switched off.** The compositor still
  reports that a copy happened for the clear timer, but the content is not taken. Link cleaning
  must read copied text to decide whether a URL needs rewriting. A compositor test covers the
  no-reading case.

## Logs

Nothing you copy is written to the log. Sizes, counts and mime types are, at debug level, so a
problem can be diagnosed without the content. Logging goes to standard error and nowhere else.

## Deleting it

The panel clears everything unpinned in one click, and an entry one at a time. To remove the
lot, including what is pinned, delete `$XDG_DATA_HOME/kavverna`. Nothing is kept anywhere else.
