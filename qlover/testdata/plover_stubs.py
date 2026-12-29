"""Lets Plover's modules be imported without its dependencies, for the differential tests.

Importing this module puts the Plover sources of `PLOVER_SRC` on the path and imports a dummy for
any missing module outside Plover, such as GUI and OS libraries.
"""

import importlib
import importlib.abc
import importlib.machinery
import os
import sys
import types

PLOVER_SRC = os.environ["PLOVER_SRC"]
sys.path.insert(0, PLOVER_SRC)


class _Dummy:
    """Stands in for any value of a module that Plover imports but formatting never uses."""

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return _Dummy()

    def __call__(self, *args, **kwargs):
        return _Dummy()

    def __iter__(self):
        return iter(())

    def __bool__(self):
        return False

    def __getitem__(self, key):
        return _Dummy()

    def __str__(self):
        return ""

    def __fspath__(self):
        return "/nonexistent"


class _DummyModule(types.ModuleType):
    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return _Dummy()


class _DummyFinder(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    """Imports a dummy for any missing module outside Plover, such as GUI and OS libraries."""

    def find_spec(self, fullname, path, target=None):
        if fullname.split(".")[0] == "plover":
            return None
        return importlib.machinery.ModuleSpec(fullname, self)

    def create_module(self, spec):
        return _DummyModule(spec.name)

    def exec_module(self, module):
        pass


sys.meta_path.append(_DummyFinder())
