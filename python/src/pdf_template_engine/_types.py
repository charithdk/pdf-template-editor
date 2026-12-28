from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Literal

from ._error import Problem

Standard = Literal["PDF/A-3a", "PDF/A-4", "PDF/A-4f", "PDF/UA-1", "PDF/UA-2"]
"""Standards that a PDF can meet: PDF/A for archives, PDF/UA for people who use screen readers. PDF/A-3a and PDF/UA-1 are
for PDF 1.7, the others for PDF 2.0. With attached files, PDF/A-4 is called PDF/A-4f."""

Version = Literal["1.7", "2.0"]
"""PDF versions that can be written. Almost all programs can open 1.7."""

Permission = Literal["print", "print-draft", "copy", "change", "comment", "fill-in", "arrange-pages"]
"""What people can do with a PDF. ``print-draft`` only allows a print of low quality."""

Relationship = Literal["unspecified", "source", "data", "alternative", "supplement"]
"""What an attached file has to do with the document:

- ``unspecified``: Nothing is said about it.
- ``source``: The document was made from the file.
- ``data``: The file has the data that the document shows.
- ``alternative``: The file says the same in another form, such as an electronic invoice.
- ``supplement``: The file adds something.
"""

InputType = Literal["text", "number", "date", "boolean", "image", "list"]
"""What the data has to contain:

- ``text``: Any text or number.
- ``number``: A number, or a text such as ``"1234.50"``.
- ``date``: A date with or without a time, or a text such as ``"2026-12-24"``.
- ``boolean``: True or false.
- ``image``: The content of a PNG, JPEG or SVG file as bytes or Base64, the text of an SVG file, or the name of an image
  in the template.
- ``list``: A list of dictionaries, which have a value for each of the ``fields``.
"""


@dataclass(frozen=True)
class Input:
    """Something the template needs from the data."""

    name: str
    """Dots group values: ``customer.name`` is the entry ``name`` of the dictionary ``customer`` in the data."""
    type: InputType
    """The type of its value."""
    required: bool = False
    """Whether there has to be a value. A required list needs at least one entry."""
    fields: tuple[Input, ...] = ()
    """What each entry of a list contains. It's empty for other types."""


@dataclass(frozen=True)
class Attachment:
    """A file that a PDF carries along, without showing it on its pages."""

    name: str
    """The name that people see, such as ``invoice.xml``."""
    content: bytes | str
    """What is in the file. Text is written as UTF-8."""
    description: str | None = None
    """What the file is, for people who see it in a list."""
    relationship: Relationship | None = None
    """What the file has to do with the document. Without it, that is ``unspecified``."""
    type: str | None = None
    """What kind of file it is, such as ``application/pdf``. Without it, the ending of the name decides."""

    @classmethod
    def from_file(
        cls,
        path: str | os.PathLike[str],
        *,
        description: str | None = None,
        relationship: Relationship | None = None,
        type: str | None = None,
    ) -> Attachment:
        """A file from the disk, under the name that it has there."""
        path = Path(path)
        return cls(path.name, path.read_bytes(), description, relationship, type)


@dataclass(frozen=True)
class Finding(Problem):
    """Something in a template that should be better."""

    level: Literal["error", "warning"]
    """With an ``error``, the template can't make a PDF that meets the ``standards``, or none at all if there are no
    standards. With a ``warning``, it can, but either not with all data, if there are ``standards``, or some people have
    trouble with the PDF."""
    standards: tuple[Standard, ...] = ()
    """The standards that it's about. If there are none, it's about all PDFs."""
    also_at: tuple[str, ...] = ()
    """More places with the same problem. The first one is in ``path``."""
    suggested_color: str | None = None
    """For text that is hard to read: the nearest shade of its colour that is easy to read, such as ``#757575``."""
    style: str | None = None
    """The style that this colour comes from, if text in this style is hard to read everywhere."""


@dataclass(frozen=True)
class Review:
    """What the PDFs from a template are like."""

    standards: tuple[Standard, ...]
    """The standards that they can meet. For PDF/A-4f, they also need at least one attached file."""
    findings: tuple[Finding, ...]
    """What stands in the way of the others, and what makes the PDFs hard to read for some people. The worst is first."""


def inputs_in(found: list[dict[str, Any]]) -> tuple[Input, ...]:
    return tuple(
        Input(input["name"], input["type"], input.get("required", False), inputs_in(input.get("fields", [])))
        for input in found
    )


def review_in(found: dict[str, Any]) -> Review:
    findings = tuple(
        Finding(
            finding["path"],
            finding["code"],
            finding["message"],
            finding["level"],
            tuple(finding["standards"]),
            tuple(finding.get("alsoAt", ())),
            finding.get("suggestedColor"),
            finding.get("style"),
        )
        for finding in found["findings"]
    )
    return Review(tuple(found["standards"]), findings)
