"""Writes LICENSES/THIRD-PARTY-NOTICES.txt: the licence texts of everything that
is inside the app. The installer brings it along, as those licences ask.
installer.sh runs it before each build, with the systems it is for. License: MIT."""
import collections
import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
MICROSOFT = """Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""


def packages():
    """Every library that ends up in the program, without build tools."""
    systems = [a for t in sys.argv[1:] or ["x86_64-pc-windows-gnu"] for a in ("--filter-platform", t)]
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", *systems],
                         cwd=HERE, capture_output=True, text=True, check=True).stdout
    meta = json.loads(out)
    by_id = {p["id"]: p for p in meta["packages"]}
    deps = {n["id"]: n["deps"] for n in meta["resolve"]["nodes"]}
    todo = [i for i in meta["workspace_members"] if by_id[i]["name"] == "desktop"]
    seen = set()
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d["pkg"] for d in deps[i] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((by_id[i] for i in seen if by_id[i]["source"]), key=lambda p: (p["name"], p["version"]))


def texts(p):
    """Its licence files. Of a choice with MIT in it, that one is enough."""
    folder = pathlib.Path(p["manifest_path"]).parent
    kinds = r"(licen[sc]e|copying|copyright|notice|unlicense)"
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and re.match(kinds, f.name, re.I)]
    # Older libraries write a choice as "MIT/Apache-2.0".
    is_a_choice = " OR " in (p["license"] or "").upper().replace("/", " OR ")
    if is_a_choice and " AND " not in p["license"]:
        files = [f for f in files if "mit" in f.name.lower()] or files
    return [f.read_text("utf-8", "replace").strip().replace("\r\n", "\n") for f in files]


def usual_texts(without):
    """The usual text, with its name, for what names a licence but brings no text."""
    mit = (HERE.parent / "LICENSE").read_text("utf-8").replace("\r\n", "\n")
    mit = mit[mit.index("Permission is hereby"):].strip()
    bsd = MICROSOFT[MICROSOFT.index("Redistribution and"):]
    bsd = bsd.replace("Microsoft Corporation", "the copyright holder")
    needed = []   # name, whose it is, the text
    for p in without:
        if p["license"] != "MPL-2.0":   # that text is a file of its own in LICENSES
            text = bsd if p["license"] == "BSD-3-Clause" else mit
            needed.append((f"{p['name']} {p['version']}", ", ".join(p["authors"]) or "its authors", text))
    needed.append(("The Rust standard library", "The Rust Project contributors", mit))
    needed.append(("nsis_tauri_utils (in the setup)", "Tauri Programme within The Commons Conservancy", mit))
    return [(name, f"Copyright (c) {who}\n\n{text}") for name, who, text in needed]


def bundled_texts():
    """What is inside the app without being a Rust library."""
    vendor = HERE / "apps/desktop/ui/vendor/xterm"
    return [
        ("@xterm/xterm 6.0.0", (vendor / "LICENSE-xterm").read_text("utf-8")),
        ("@xterm/addon-fit 0.11.0", (vendor / "LICENSE-addon-fit").read_text("utf-8")),
        ("WebView2Loader.dll", MICROSOFT),
    ]


def introduction(all_packages, without):
    """The first page: what is in the app and where its source code is."""
    out = [
        "Taricha contains the open software below. Thank you to everyone who made it.",
        "Taricha itself is under the MIT License. The add-ons it puts into other apps",
        "name their own licence at the top; those texts are beside this file.",
        "",
        "Libraries, with the licence and the place of the source code:",
        "",
    ]
    for p in all_packages:
        place = p["repository"] or "https://crates.io/crates/" + p["name"]
        out.append(f"  {p['name']} {p['version']}: {p['license'] or 'see its text'}, {place}")
    out += [
        "",
        "The libraries under MPL-2.0 are used unchanged; their source is at the places above.",
        "",
        "Also in it or made with it: the Rust standard library (MIT or Apache-2.0,",
        "https://github.com/rust-lang/rust), the MinGW-w64 runtime (https://www.mingw-w64.org),",
        "and in the setup NSIS (zlib licence, https://nsis.sourceforge.io).",
    ]
    if without:
        names = ", ".join(p["name"] for p in without)
        out += ["", "These bring no text of their own. The usual one of the licence named above is below, or beside this file:", "  " + names]
    return out


def main():
    all_packages = packages()
    # Many libraries share the same text: it is written once, below all their names.
    # The key is the text without its line breaks, or a name where there is one of each.
    same, without = collections.OrderedDict(), []
    for p in all_packages:
        found = texts(p)
        if not found:
            without.append(p)
        for t in found:
            same.setdefault(re.sub(r"\s+", " ", t), (t, []))[1].append(f"{p['name']} {p['version']}")
    for name, text in usual_texts(without):
        same[name] = (text, [name])
    for name, text in bundled_texts():
        same.setdefault(name, (text.strip(), [name]))

    out = introduction(all_packages, without)
    line = "=" * 78
    for text, names in same.values():
        out += ["", line, ", ".join(names), line, "", text]
    to = HERE.parent / "LICENSES" / "THIRD-PARTY-NOTICES.txt"
    to.write_text("\n".join(out) + "\n", "utf-8", newline="\n")
    print(f"{to.name}: {len(all_packages)} libraries, {len(same)} texts, {len(without)} without a text")


main()
