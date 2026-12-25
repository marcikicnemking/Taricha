# Contributing to Taricha

Bug reports, ideas, bridges, skill packs and code are all welcome. For a bigger change, open an issue
first, so you don't work on something that won't fit.

## Rules
1. **Never publish private data.** No API keys, passwords, private files or paths with your name in them:
   not in code, issues, screenshots or commit messages. Your git name and email become public with your
   commits; GitHub can give you a private email address for that.
2. **Only send what you may share.** It has to be your own work, or something with a licence that allows
   it. Say where it comes from. This also goes for code an AI wrote for you: read it, understand it and
   test it before you send it.
3. **Don't copy from other apps.** No code, logos or files from the apps Taricha works with, and no help
   with getting around a paid app's licence.
4. **Report security holes in private.** See [SECURITY.md](SECURITY.md). Please don't open an issue for one.
5. **Be kind.** Talk about the work and not the person. Insults, threats and spam are removed, and whoever
   keeps doing it is blocked.

## Your licence
What you send is under the same licence as the part you change: the [MIT License](LICENSE) for the app, and
the licence named at the top of the file for a script in `Backend/bridges/`. You keep the copyright of your work.
There is nothing to sign.

A new library must have a licence that allows its use in an MIT app. No GPL inside the app itself.

## What Taricha must keep
A change that breaks one of these isn't accepted:

- No accounts, tracking or ads. Taricha only contacts the AI provider or server the user chose,
  and GitHub when the user clicks Check for updates.
- API keys stay in the system's keychain, never in a file.
- The AI does nothing without the user's click on Allow, for each change, and there is no way to allow
  everything at once. It can't run files, delete files, start connections or type in the terminal.
- Files, apps and connections start only when the user clicks.
- Other apps link only through this computer (`127.0.0.1`), and only after both sides have proved who they are.
- Skill packs hold data and never code.
- An export never replaces a file, and never offers a format it can't really write.

## Sending a change
1. Work from branch `b` and send the pull request to `b`. `main` is a clean copy of the app.
2. Keep to one subject in each pull request, and say what changes for the user.
3. The app itself is in Rust and its page in plain JavaScript. Python and TypeScript are only for scripts inside
   other apps.
4. Add a test for what you fix. Something new that comes in from outside, such as a file type or a
   connection, needs a test that tries to break in.
5. If a button, menu or stored setting changes, change the Help guide, `AGENTS.md` and
   [PRIVACY.md](PRIVACY.md) where they mention it.
6. Run these in `Backend/` before you send it:

```bash
cargo clippy
cargo test
python bridges/shared/test_taricha_cli.py
python bridges/shared/test_taricha_link.py
node apps/desktop/tests/run.mjs   # the page: needs Node and Edge, Chrome or Chromium, takes a minute
```

How to build it is in the [README](README.md). There are separate guides for
[a new bridge](docs/BRIDGES.md) and [a new skill pack](docs/PACKS.md).
