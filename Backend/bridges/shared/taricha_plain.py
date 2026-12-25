# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: MIT
# Runs a script written for Blender, FreeCAD, KiCad, QGIS or Krita in plain
# Python: python3 -c <this file> <script>. The modules of those apps exist only
# inside them, so here a stand-in takes their place: its commands do nothing,
# the rest of the script runs. A module that is really installed is used.
import builtins
import importlib.machinery
import os
import sys

APPS = {"bpy": "Blender", "bmesh": "Blender", "mathutils": "Blender", "FreeCAD": "FreeCAD", "FreeCADGui": "FreeCAD",
        "Part": "FreeCAD", "pcbnew": "KiCad", "qgis": "QGIS", "krita": "Krita"}


class Nothing:
    def __init__(self, name):
        self.__dict__["_name"] = name

    def __getattr__(self, key):
        if key.startswith("__"):
            raise AttributeError(key)
        made = self.__dict__[key] = Nothing(self._name + "." + key)
        return made

    def __setattr__(self, key, value):
        # A list or tuple would lack what the app's own type has (location.x).
        if not isinstance(value, (tuple, list)):
            self.__dict__[key] = value

    def __call__(self, *args, **kw):
        # Used as a decorator, it must leave the function as it is.
        return args[0] if len(args) == 1 and not kw and type(args[0]).__name__ == "function" else self

    def __repr__(self):
        return "<" + self._name + ", only in " + APPS[self._name.split(".")[0]] + ">"

    def __mro_entries__(self, bases):
        return ()

    def _same(self, *args):
        return self

    __getitem__ = __enter__ = __neg__ = __abs__ = _same
    __add__ = __radd__ = __sub__ = __rsub__ = __mul__ = __rmul__ = __truediv__ = __rtruediv__ = __matmul__ = __pow__ = __or__ = __ror__ = _same

    def __setitem__(self, key, value): pass
    def __delitem__(self, key): pass
    def __exit__(self, *args): return False
    def __iter__(self): return iter(())
    def __len__(self): return 0
    def __instancecheck__(self, thing): return isinstance(thing, Nothing)
    def __bool__(self): return True
    def __float__(self): return 0.0
    def __index__(self): return 0
    def __lt__(self, other): return False
    __gt__ = __le__ = __ge__ = __lt__


class Finder:
    """Steps in only for modules that are nowhere else."""
    def find_spec(self, name, path=None, target=None):
        top = name.split(".")[0]
        if top not in APPS:
            return None
        if name == top:
            # Looked for by name: Python would read the script's whole folder.
            beside = os.path.join(sys.path[0], name)
            if os.path.exists(beside + ".py") or os.path.isdir(beside) or importlib.machinery.PathFinder.find_spec(name, sys.path[1:]):
                return None
        elif not isinstance(sys.modules[top].__spec__.loader, Finder):
            return None
        if name == top:
            print(f"{name} works only in {APPS[top]}: its commands do nothing here, the rest runs.")
        return importlib.machinery.ModuleSpec(name, self, is_package=True)

    def create_module(self, spec): return None

    def exec_module(self, module):
        stand_in = Nothing(module.__name__)
        module.__getattr__ = lambda key: getattr(stand_in, key)


sys.meta_path.insert(0, Finder())
# In the apps a script's sliders come from this; here they keep their start value.
builtins.control = lambda name, value=0, *limits: value
script = sys.argv[1]
sys.argv = sys.argv[1:]
sys.path[0] = script.replace("\\", "/").rpartition("/")[0]
main = {"__name__": "__main__", "__file__": script, "__builtins__": builtins}
sys.modules["__main__"].__dict__.update(main)
try:
    with open(script, "rb") as f:
        code = compile(f.read(), script, "exec")
    exec(code, sys.modules["__main__"].__dict__)
except Exception as e:
    import traceback
    # Without the line of this file.
    traceback.print_exception(type(e), e, e.__traceback__.tb_next)
    sys.exit(1)
