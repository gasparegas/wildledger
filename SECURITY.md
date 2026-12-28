# Security

## Reporting a problem

Use **Report a vulnerability** on the repository's *Security* tab. If that button
is not there, open an issue that only asks for a private way to reach the
maintainer, with no details.

Only the latest code is fixed. This is a spare-time project with no promised
response time.

## What runs with raised rights

Only `wildledger-scan` (`desktop/scan`). The app itself runs as you.

- Without "Don't ask me again", macOS asks for an administrator password at each
  reading. The reader inside the app is first copied to a folder only root can
  write, checked against the hash the app was built with, run from there, then
  deleted.
- With it, a copy is installed in `/Library/PrivilegedHelperTools`, owned by root
  and set-uid. It serves only the user who installed it, takes its request on
  standard input, and checks that the process it reads is that user's Arena.

## Known limits

- The app is not signed with an Apple Developer ID. Other software running as you
  could replace the whole app, hash included, and receive administrator rights
  the next time you type your password.
- Any program you run can use the installed reader to read your collection.
- A replaced app could install something else when you enter your password.
- Deleting the app leaves the installed reader behind. See the
  [README](README.md#dont-ask-me-again-optional) to remove it.
- The Python version is started with `sudo` and has the same weakness if its files
  are changed.
