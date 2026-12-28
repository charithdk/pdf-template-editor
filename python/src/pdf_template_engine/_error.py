from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Literal

ErrorCode = Literal[
    "invalid-template",
    "unsupported-template",
    "invalid-data",
    "invalid-font",
    "invalid-image",
    "invalid-options",
]
"""What kind of thing is wrong:

- ``invalid-template``: The file isn't a usable template.
- ``unsupported-template``: The template needs a newer version of this library.
- ``invalid-data``: The data doesn't fit the template's inputs.
- ``invalid-font`` and ``invalid-image``: A font or an image in the template can't be used.
- ``invalid-options``: The options don't make sense.
"""


@dataclass(frozen=True)
class Problem:
    """One thing to fix."""

    path: str
    """Where it is: ``items[2].price`` in data, ``body[4].rows[1]`` in a template."""
    code: str
    """What is wrong. In data, that is ``missing``, ``wrong-type``, ``bad-image``, ``missing-letter``, ``bad-barcode``,
    ``bad-value`` or ``too-long``."""
    message: str
    """What is wrong as an English sentence, without a full stop at its end."""

    def __str__(self) -> str:
        return self.message


class PdfTemplateError(Exception):
    """Something is wrong with a template, its data or the options. The message says everything a log file needs."""

    code: ErrorCode
    """What kind of thing is wrong."""
    problems: tuple[Problem, ...]
    """Everything that has to be fixed, for example to show each message next to a field. It's empty if the message is
    about the whole file or all of the data."""

    def __init__(self, code: ErrorCode, message: str, problems: tuple[Problem, ...] = ()) -> None:
        # With all of them, it can be sent to another process.
        super().__init__(code, message, problems)
        self.code = code
        self.problems = problems

    def __str__(self) -> str:
        return str(self.args[1])


def problems_in(found: list[dict[str, Any]]) -> tuple[Problem, ...]:
    return tuple(Problem(problem["path"], problem["code"], problem["message"]) for problem in found)
