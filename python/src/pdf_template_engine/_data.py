"""Writes data as the JSON that the engine reads, in the same way as the libraries for the other languages."""

from __future__ import annotations

import base64
import json
import re
from collections.abc import Iterable, Mapping
from datetime import date, datetime
from decimal import Decimal, InvalidOperation
from io import IOBase
from numbers import Integral, Real
from typing import Any


def to_json(data: object) -> bytes:
    """Writes dictionaries, lists, text, numbers, booleans and dates, and files as Base64."""
    out: list[str] = []
    _write(data, "", out)
    return "".join(out).encode()


def to_bytes(text: str) -> bytes:
    # As in the other languages, half of a letter that was cut off isn't printed. Python would refuse it.
    return re.sub("[\ud800-\udfff]", "\ufffd", text).encode()


def _write(value: Any, path: str, out: list[str]) -> None:
    if value is None:
        out.append("null")
    elif isinstance(value, str):
        out.append(json.dumps(value))
    elif isinstance(value, bool):
        out.append("true" if value else "false")
    elif isinstance(value, float):
        out.append(_float(value))
    elif isinstance(value, Integral):
        out.append(str(int(value)))
    elif isinstance(value, Decimal):
        out.append(_decimal(value))
    elif isinstance(value, Real):
        out.append(_other_number(value))
    elif isinstance(value, datetime):
        # What the clock shows there, whatever the time zone is.
        out.append(f'"{value.replace(tzinfo=None).isoformat()}"')
    elif isinstance(value, date):
        out.append(f'"{value.isoformat()}"')
    elif isinstance(value, (bytes, bytearray, memoryview)):
        out.append(f'"{base64.b64encode(value).decode()}"')
    elif isinstance(value, Mapping):
        separator = "{"
        for key, entry in value.items():
            out.append(f"{separator}{json.dumps(str(key))}:")
            _write(entry, f"{path}.{key}" if path else str(key), out)
            separator = ","
        out.append("{}" if separator == "{" else "}")
    elif isinstance(value, Iterable) and not isinstance(value, IOBase):
        separator = "["
        for i, entry in enumerate(value):
            out.append(separator)
            _write(entry, f"{path}[{i}]", out)
            separator = ","
        out.append("[]" if separator == "[" else "]")
    elif type(value).__module__ == "numpy":
        # A boolean or a date. Python can't hold all of its dates, but as text, they look like all others.
        _write(str(value) if value.dtype.kind == "M" else value.item(), path, out)
    else:
        kind = f"{type(value).__module__}.{type(value).__qualname__}".removeprefix("builtins.")
        raise TypeError(
            f"{path or 'The data'} is a {kind}. Turn it into text, a number, a date, a dictionary or a list. "
            "Files have to be bytes."
        )


def _float(value: float) -> str:
    """Writes a number with as few digits as it takes to tell it from all others, exactly like JavaScript."""
    text = float.__repr__(value)
    if not text[-1].isdigit():
        # JSON doesn't have it. As text, the engine says what's wrong with it.
        return {"nan": '"NaN"', "inf": '"Infinity"', "-inf": '"-Infinity"'}[text]
    if "e" not in text:
        return text.removesuffix(".0") if value else "0"
    sign, numbers, exponent = Decimal(text).as_tuple()
    digits = "".join(map(str, numbers))
    # Where the decimal point goes, counted from the first digit.
    point = len(digits) + int(exponent)
    if 0 < point <= 21:
        text = digits.ljust(point, "0")
    elif -6 < point <= 0:
        text = f"0.{'0' * -point}{digits}"
    else:
        text = f"{digits[0]}{'.' if len(digits) > 1 else ''}{digits[1:]}e{point - 1:+d}"
    return f"-{text}" if sign else text


def _decimal(value: Decimal) -> str:
    if not value.is_finite():
        return f'"{value}"'
    return str(value if value else value.copy_abs())


def _other_number(value: Real) -> str:
    # The short ones from NumPy write themselves with the digits that they really have.
    try:
        return _decimal(Decimal(str(value)))
    except InvalidOperation:
        return _float(float(value))
