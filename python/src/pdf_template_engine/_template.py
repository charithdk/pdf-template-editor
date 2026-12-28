from __future__ import annotations

import base64
import copy
import json
import os
import secrets
from collections.abc import Iterable, Mapping
from datetime import datetime, timezone
from decimal import Decimal
from pathlib import Path
from typing import Any, BinaryIO

from ._data import to_bytes, to_json
from ._engine import pool
from ._error import PdfTemplateError, Problem, problems_in
from ._types import Attachment, Input, Permission, Review, Standard, Version, inputs_in, review_in


class _NotGiven:
    def __repr__(self) -> str:
        return "<not given>"


# A password that somebody forgot to set is often None. That must not lead to a PDF that everybody can open.
_NOT_GIVEN: Any = _NotGiven()


class PdfTemplate:
    """A template that can be filled in.

        template = PdfTemplate.load("invoice.pdftemplate")
        pdf = template.render({"customer": {"name": "Harbour Books Ltd"}})

    Load a template once and keep it, because the first PDF takes longest. Any number of threads can use it at once.
    """

    def __init__(self, content: bytes) -> None:
        """Opens a template from the content of its file. `load` does the same, and also takes paths and open files."""
        self._file = content
        info = json.loads(pool.use(content, lambda engine: engine.call("info")), parse_float=Decimal)
        self._title: str = info["title"] or ""
        self._inputs = inputs_in(info["inputs"])
        self._sample: dict[str, Any] = info["sample"]

    @classmethod
    def load(cls, file: str | os.PathLike[str] | bytes | BinaryIO) -> PdfTemplate:
        """Opens a ``.pdftemplate`` file. This takes its path, its content, or an open file, which it reads to its end.

        Raises `PdfTemplateError` if it isn't a template, is damaged or needs a newer version of this library.
        """
        if isinstance(file, (str, os.PathLike)):
            return cls(Path(file).read_bytes())
        content = file if isinstance(file, (bytes, bytearray, memoryview)) else file.read()
        if isinstance(content, str):
            raise TypeError('Open the file with open(path, "rb"). Without the "b", it is read as text.')
        return cls(bytes(content))

    @property
    def title(self) -> str:
        """The title of the PDFs that it makes."""
        return self._title

    @property
    def inputs(self) -> tuple[Input, ...]:
        """What the template needs."""
        return self._inputs

    @property
    def sample(self) -> dict[str, Any]:
        """A complete example of the data. Each time, this is a new copy, which you can change."""
        return copy.deepcopy(self._sample)

    def render(
        self,
        data: Mapping[str, Any] | str | bytes,
        *,
        standards: Iterable[Standard] = (),
        version: Version | None = None,
        date: datetime | None = None,
        include_template: bool = False,
        attachments: Iterable[Attachment] = (),
        password: str = _NOT_GIVEN,
        permissions: Iterable[Permission] | None = None,
        owner_password: str = _NOT_GIVEN,
    ) -> bytes:
        """Fills in the template and returns the PDF.

        Raises `PdfTemplateError` if something is missing or wrong. It lists everything that has to be fixed.

        Args:
            data: A value for each input, or the same as JSON. Besides text and numbers, values can be booleans, dates,
                bytes with the content of a PNG, JPEG or SVG file, other dictionaries, and lists.
            standards: Standards that the PDF has to meet, such as ``["PDF/A-3a", "PDF/UA-1"]``.
            version: The PDF version. Without it, 1.7, or what the standards need.
            date: When the PDF says it was made. Without it, that is now. Everything else being equal, the same date gives
                the same file, byte for byte, unless it's locked. Fractions of a second are left out. A date without a time
                zone is in that of the computer.
            include_template: Attaches the template file to the PDF. To change the template later, open the PDF in the
                editor.
            attachments: Files that only this PDF gets, such as the data of an invoice as XML. PDF/A-4 allows none, but
                PDF/A-4f does.
            password: People need this password to open the PDF, which is encrypted with AES-256. PDF/A doesn't allow
                passwords.
            permissions: What people can do with the PDF. Without this option, that is everything. PDF programs follow it,
                but it's no protection against somebody who writes a program of their own.
            owner_password: People who open the PDF with this password can do everything with it, whatever ``permissions``
                says. Without it, nobody can.
        """
        made = datetime.now(timezone.utc) if date is None else date.astimezone(timezone.utc)
        options: dict[str, Any] = {
            "date": made.strftime("%Y-%m-%dT%H:%M:%SZ"),
            "standards": _names(standards),
            "version": version,
            "includeTemplate": include_template,
            "attachments": [_attachment(file) for file in attachments],
            "permissions": None if permissions is None else _names(permissions),
            # The engine has no source of random numbers. It only needs them to lock a PDF.
            "random": _base64(secrets.token_bytes(32)),
        }
        for name, given in {"password": password, "ownerPassword": owner_password}.items():
            if given is None:
                name = "password" if name == "password" else "owner_password"
                message = f"The option {name} is None. Leave it out if the PDF doesn't need one."
                raise PdfTemplateError("invalid-options", message)
            if given is not _NOT_GIVEN:
                options[name] = given
        json_data, json_options = _json(data), json.dumps(options).encode()
        return pool.use(self._file, lambda engine: engine.call("render", json_data, json_options))

    def check(self, data: Mapping[str, Any] | str | bytes) -> tuple[Problem, ...]:
        """Lists everything that is missing or wrong in the data, without making a PDF. If nothing is, it's empty."""
        json_data = _json(data)
        return problems_in(json.loads(pool.use(self._file, lambda engine: engine.call("check_data", json_data))))

    def review(self) -> Review:
        """Says which standards PDFs from this template can meet, and lists what stands in the way of the others or makes
        the PDFs hard to read for some people. It looks at the pages with the sample data."""
        return review_in(json.loads(pool.use(self._file, lambda engine: engine.call("review"))))

    def __repr__(self) -> str:
        return f"<PdfTemplate {self._title!r}>"


def _names(names: Iterable[str]) -> str | list[str]:
    # Text is also a list of letters. If somebody forgets the brackets around a name, the engine says that better.
    return names if isinstance(names, str) else list(names)


def _json(data: Mapping[str, Any] | str | bytes) -> bytes:
    if isinstance(data, (bytes, bytearray, memoryview)):
        return bytes(data)
    return to_bytes(data) if isinstance(data, str) else to_json(data)


def _base64(content: bytes) -> str:
    return base64.b64encode(content).decode()


def _attachment(file: Attachment) -> dict[str, str | None]:
    content = to_bytes(file.content) if isinstance(file.content, str) else file.content
    return {
        "name": file.name,
        "content": _base64(content),
        "description": file.description,
        "relationship": file.relationship or "unspecified",
        "type": file.type,
    }
