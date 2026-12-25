# Contributing to Taricha

Bug reports, ideas, bridges, skill packs and code are all welcome. For a bigger change, open an issue
first, so you don't work on something that won't fit.

## Rules
1. **Never publish private data.** No API keys, passwords, private files or paths with your name in them:
   not in code, issues, screenshots or commit messages. Your git name and email become public with your
   commits; GitHub can give you a private email address for that.
2. **Only send what you may share.** It has to be your own work, or something with a license that allows
   it. Say where it comes from. This also goes for code an AI wrote for you: read it, understand it and
   test it before you send it.
3. **Don't copy from other apps.** No code, logos or files from the apps Taricha works with, and no help
   with getting around a paid app's license.
4. **Report security holes in private.** See [SECURITY.md](SECURITY.md). Please don't open an issue for one.
5. **Be kind.** Talk about the work and not the person. Insults, threats and spam are removed, and whoever
   keeps doing it is blocked.

## Your license
What you send is under the same license as the part you change: the [MIT License](LICENSE) for the app, and
the license named at the top of the file for a script in `Backend/bridges/`. You keep the copyright of your work.
There is nothing to sign.

A new library must have a license that allows its use in an MIT app. No GPL inside the app itself.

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

## Do you have to build it?
Only to change the app's code. To use Taricha, take the installer in the [README](README.md#install).

| What you send | Build it? |
|---|---|
| A bug report, an idea or a text fix | No |
| A skill pack | No: try it in the installed app, from `.taricha/packs` in your user folder |
| The page (JavaScript) or an add-on (Python) | Not for their tests, only to see it in the app |
| The core (Rust) | Yes |

## Building it
You need [Git](https://git-scm.com), [Rust](https://rustup.rs) and what
[Tauri needs](https://tauri.app/start/prerequisites/) on your system. So far Taricha has been built on Linux, the
Windows version too, and on a Mac.

```bash
git clone https://github.com/marcikicnemking/Taricha.git
cd Taricha/Backend
cargo install tauri-cli
cargo tauri dev
```

`cargo test` runs the tests. How the installers are made is in [AGENTS.md](AGENTS.md).

## Sending a change
1. Fork the repository, make a branch from `main` in your copy, and open a pull request to `main`. Nothing is
   added until it has been reviewed.
2. Keep to one subject in each pull request, and say what changes for the user.
3. The app itself is in Rust and its page in plain JavaScript. Python and TypeScript are only for scripts inside
   other apps.
4. Add a test for what you fix. Something new that comes in from outside, such as a file type or a
   connection, needs a test that tries to break in.
5. If a button, menu or stored setting changes, change the Help guide, `AGENTS.md` and
   [PRIVACY.md](PRIVACY.md) where they mention it.
6. Run the tests of the part you changed, in `Backend/`:

```bash
# The core
cargo clippy
cargo test

# The add-ons
python bridges/shared/test_taricha_cli.py
python bridges/shared/test_taricha_link.py

# The page: needs Node and Edge, Chrome or Chromium, takes a minute
node apps/desktop/tests/run.mjs
```

GitHub runs all of them on each pull request. There are separate guides for
[a new bridge](docs/BRIDGES.md) and [a new skill pack](docs/PACKS.md).
