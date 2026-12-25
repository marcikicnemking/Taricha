# Security

## Report a hole
On GitHub, open the Security tab and choose Report a vulnerability. Please don't describe a hole in
an issue, because everyone can read those. Never paste a key anywhere.

## What Taricha promises
- **Keys** are in your system's keychain. Where there is none, Taricha keeps a key in memory until you
  close it. A key goes over an unprotected connection only to this computer or your home network.
- **Network:** Taricha itself talks to the AI provider or server you chose and, when you click
  Check for updates, to GitHub. To nobody else. With a model
  on this computer your messages stay here. What Microsoft's WebView2 sends is in [PRIVACY.md](PRIVACY.md).
- **Other apps** link through a port that only this computer can reach. Taricha and its add-ons prove to
  each other who they are before any code, part or file is sent.
- **The AI changes nothing by itself.** With Make changes off, which is how it starts, it only writes text.
  With it on, it can suggest a change to formulas, parts in Blender and FreeCAD, or a file of the open
  project, and code for an app. Each one waits on a card that shows all of it, and only your click on
  Allow does it, once. There is no setting that allows everything. It can't delete files, start
  connections, run your files or type in a terminal, and it never reads files made for passwords.
- **Nothing starts by itself.** Files, connections and apps start when you click. The one exception is
  the setting that opens the apps from last time.
- **Your files:** the file commands stay inside the open folder, don't replace a file, and delete to
  the recycle bin. The editor keeps the older versions.
- **Pictures of an app** are taken only while it is Inside, and the status bar says so.
- **Skill packs and plugins** are only read as text. Nothing in them runs.

## What it doesn't hold back
A program that already runs under your name can read what you can read. A file that you run yourself,
or code of the AI that you allow, isn't locked in: it can do what you can do. The releases aren't signed yet.

## How it is checked
Tests try to break in: with what an AI could write (`studio-core/src/agent/tests.rs`), through the port (`bridge-hub/tests/break_in.rs`), with damaged files
(`formats/tests/hostile.rs`), with a hostile project folder (`scm.rs`) and with destructive text in
every field (`studio-core/tests/typed_nonsense.rs`). On GitHub, `cargo-audit` and `cargo-deny` look
for known holes in the libraries, and TruffleHog looks for keys.
