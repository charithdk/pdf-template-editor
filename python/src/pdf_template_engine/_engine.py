"""Runs the engine, which is WebAssembly. ``engine/src/abi.rs`` describes how data goes in and out."""

from __future__ import annotations

import json
import os
import threading
from collections.abc import Callable
from importlib import resources
from typing import TypeVar

import wasmtime

from ._error import PdfTemplateError, problems_in

T = TypeVar("T")


class Engine:
    """One running copy of the engine, with at most one template open. It can only do one thing at a time."""

    file: bytes | None = None
    """The template that is open."""

    def __init__(self, compiler: wasmtime.Engine, module: wasmtime.Module) -> None:
        self._store = wasmtime.Store(compiler)
        self._exports = wasmtime.Instance(self._store, module, []).exports(self._store)
        memory = self._exports["memory"]
        assert isinstance(memory, wasmtime.Memory)
        self._memory = memory

    def open(self, file: bytes) -> None:
        if self.file is not file:
            self.file = None
            self.call("open_file", file)
            self.file = file

    def call(self, name: str, *arguments: bytes) -> bytes:
        """Calls the engine. After a `PdfTemplateError`, it can be used again. After any other one, it can't."""
        try:
            numbers = []
            for argument in arguments:
                pointer = self._run("engine_alloc", len(argument))
                self._memory.write(self._store, argument, pointer)
                numbers += [pointer, len(argument)]
            reply = self._run(name, *numbers)
            content, has_failed = self._read(reply)
            self._run("engine_free", reply, len(content) + 8)
        except (wasmtime.Trap, wasmtime.WasmtimeError) as error:
            raise RuntimeError(f"The PDF engine failed. {self._reason()}".rstrip()) from error
        if has_failed:
            found = json.loads(content)
            raise PdfTemplateError(found["code"], found["message"], problems_in(found.get("problems", [])))
        return content

    @property
    def is_large(self) -> bool:
        """Whether it has used so much memory that it isn't worth keeping. It never gives any back."""
        return self._memory.data_len(self._store) > 100_000_000

    def _run(self, name: str, *numbers: int) -> int:
        function = self._exports[name]
        assert isinstance(function, wasmtime.Func)
        # Pointers have no sign, but the numbers of WebAssembly do.
        return int(function(self._store, *numbers) or 0) & 0xFFFFFFFF

    def _read(self, reply: int) -> tuple[bytes, bool]:
        head = self._memory.read(self._store, reply, reply + 8)
        end = reply + 8 + int.from_bytes(head[:4], "little")
        return bytes(self._memory.read(self._store, reply + 8, end)), any(head[4:])

    def _reason(self) -> str:
        reply = self._run("engine_failure")
        return self._read(reply)[0].decode() if reply else ""


class Pool:
    """The engines for all templates. As many can work at once as the computer has processors, and others wait.

    So a server with hundreds of threads and templates doesn't need hundreds of engines.
    """

    def __init__(self) -> None:
        self._processors = os.cpu_count() or 1
        # What nobody uses at the moment. There is one place for each processor, which is empty until somebody needs it.
        self._idle: list[Engine | None] = []
        self._compiled: tuple[wasmtime.Engine, wasmtime.Module] | None = None
        self._start()
        if hasattr(os, "register_at_fork"):
            # A forked process has none of the other threads, so nobody would ever give back what they hold.
            os.register_at_fork(after_in_child=self._start)

    def _start(self) -> None:
        self._idle = [None] * (self._processors - len(self._idle)) + self._idle
        self._free = threading.BoundedSemaphore(self._processors)
        self._lock = threading.Lock()

    def use(self, file: bytes, run: Callable[[Engine], T]) -> T:
        """Runs something in an engine that has this template open."""
        with self._free:
            engine = self._take(file)
            try:
                engine = engine or self._new_engine()
                engine.open(file)
                return run(engine)
            except PdfTemplateError:
                raise
            except BaseException:
                engine = None  # It can't be used again.
                raise
            finally:
                self._give_back(engine)

    def _take(self, file: bytes) -> Engine | None:
        with self._lock:
            for i in reversed(range(len(self._idle))):
                engine = self._idle[i]
                if engine and engine.file is file:
                    return self._idle.pop(i)
            # Otherwise, take the first place. It is empty, or its engine has had nothing to do for the longest time.
            # If Ctrl+C stopped an earlier call at a bad moment, there can be none left.
            return self._idle.pop(0) if self._idle else None

    def _give_back(self, engine: Engine | None) -> None:
        with self._lock:
            if engine is None or engine.is_large:
                self._idle.insert(0, None)
            else:
                self._idle.append(engine)

    def _new_engine(self) -> Engine:
        with self._lock:
            self._compiled = self._compiled or _compile()
        return Engine(*self._compiled)


def _compile() -> tuple[wasmtime.Engine, wasmtime.Module]:
    config = wasmtime.Config()
    try:
        # Turning the engine into code for this computer takes a second or two. Wasmtime keeps the result in the folder
        # that the system has for such things.
        config.cache = True
    except wasmtime.WasmtimeError:
        pass  # There is no such folder, or nothing can be written there.
    compiler = wasmtime.Engine(config)
    file = resources.files(__package__).joinpath("engine.wasm")
    return compiler, wasmtime.Module(compiler, file.read_bytes())


pool = Pool()
