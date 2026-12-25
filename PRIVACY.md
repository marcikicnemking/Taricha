# Privacy

Taricha has no account, no server and no telemetry. Its author receives nothing from you. It sets no cookies.

**On your computer.** Settings and text you haven't saved yet are in the app's own storage. The folder `.taricha`
in your home folder holds your chats, formulas, connections, own skills and plugins, older versions of your files, a
list of the skills and plugins found on this computer, the last code of the AI that you allowed, and the key that Taricha and its add-ons know each other by.
API keys are in your system's keychain, each with the address of its server, or only in memory where there is none.
When you open Blender, FreeCAD, KiCad, QGIS, Krita or VS Code from Taricha, it puts its add-on, with a copy of
that add-on key, in the app's own add-on folder. KiCad keeps its add-ons in your Documents folder. If OneDrive or
another service backs that folder up, it also uploads the add-on and that key. The key only works on this computer and
opens nothing online.

**What is sent.** When you send a message to the AI, it goes to the provider or server you chose, together with
the conversation, your attachments, the names of the apps whose label is on, and the field, skill pack, skills
and rules you turned on. While Make changes is on, these go along too: your formulas, the names, sizes and places of
the parts in the apps whose label is on, and the names of the files in the open project. The text of a file goes along
only when you name that file or the AI asks to read it, which you see in the answer. Files made for passwords and keys
never do. That provider's own privacy terms apply. With a model on your own computer, all of this
stays there.

**Updates.** Only when you click Check for updates, Taricha asks GitHub which version is the newest. It sends nothing
about you or your work, but GitHub sees your IP address, as with any website, and its own privacy terms apply.

**Windows.** The window is drawn by Microsoft Edge WebView2, which may send diagnostic data and crash reports to
Microsoft. Windows lets you limit this under Diagnostics & feedback. If WebView2 is missing, the setup downloads it
from Microsoft.

**Other apps.** Apps and websites that you open from Taricha follow their own rules.

**Deleting.** You can delete chats in the app. Uninstalling leaves your things in place, because older versions of
your files are among them. To remove everything:

1. In the AI settings, choose each provider you gave a key for and click Forget saved key.
2. Uninstall Taricha. On Windows, tick Delete the application data: that is the settings and unsaved text.
   On Linux they are in `~/.local/share/app.taricha.desktop`, and on a Mac in the folders with that name in `~/Library`.
3. Delete the folder `.taricha` in your home folder and, on Windows, `%LOCALAPPDATA%\TarichaHelper`.
4. Remove the add-on in each app that has it: it is called Taricha link or `taricha_link`.
