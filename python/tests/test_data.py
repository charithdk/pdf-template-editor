from __future__ import annotations

import sys
from datetime import date, datetime, timedelta, timezone
from decimal import Decimal
from fractions import Fraction
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from pdf_template_engine._data import to_json


def write(data: Any) -> str:
    return to_json(data).decode()


def test_writes_numbers_like_javascript() -> None:
    # The texts come from JSON.stringify.
    numbers = {
        0.1: "0.1",
        0.1 + 0.2: "0.30000000000000004",
        2e-3: "0.002",
        1250.0: "1250",
        -12.5: "-12.5",
        -0.0: "0",
        2e23: "2e+23",
        1e16: "10000000000000000",
        123456789012345680000.0: "123456789012345680000",
        1e20: "100000000000000000000",
        1e21: "1e+21",
        1e-5: "0.00001",
        1.5e-5: "0.000015",
        1e-6: "0.000001",
        1.5e-7: "1.5e-7",
        2.0**53: "9007199254740992",
        2.0**83: "9.671406556917033e+24",
        5e-324: "5e-324",
        -sys.float_info.max: "-1.7976931348623157e+308",
    }
    assert {number: write(number) for number in numbers} == numbers


def test_writes_other_numbers_as_they_are() -> None:
    assert write(-(2**63)) == "-9223372036854775808"
    assert write(123456789012345678901234567890) == "123456789012345678901234567890"
    assert write(Decimal("12.50")) == "12.50"
    assert write(Decimal("-0.00")) == "0.00"
    assert write(Decimal("3E+2")) == "3E+2"
    assert write([Fraction(1, 4), Fraction(1, 3)]) == "[0.25,0.3333333333333333]"


def test_writes_dictionaries_and_lists() -> None:
    assert write({}) == "{}"
    assert write(()) == "[]"
    assert write([None, True, False, "a"]) == '[null,true,false,"a"]'
    assert write({"items": ({"name": name} for name in "AB")}) == '{"items":[{"name":"A"},{"name":"B"}]}'
    assert write({1: {2026: "x"}.keys()}) == '{"1":[2026]}'


def test_writes_any_text() -> None:
    assert write('"a\\b"\n\0 é日😀') == '"\\"a\\\\b\\"\\n\\u0000 \\u00e9\\u65e5\\ud83d\\ude00"'
    assert write("\ud83d-\ude00") == '"\\ud83d-\\ude00"'


def test_writes_dates_as_they_are_on_the_clock() -> None:
    tokyo = timezone(timedelta(hours=9))
    assert write(date(2026, 12, 24)) == '"2026-12-24"'
    assert write(datetime(2026, 12, 24, 14, 30)) == '"2026-12-24T14:30:00"'
    assert write(datetime(2026, 12, 24, 14, 30, 5, 678000, tokyo)) == '"2026-12-24T14:30:05.678000"'


def test_writes_files_as_base64() -> None:
    file = b"\x89PNG\r"
    assert write({"logo": file}) == '{"logo":"iVBORw0="}'
    assert write([bytearray(file), memoryview(file)[1:]]) == '["iVBORw0=","UE5HDQ=="]'


def test_writes_what_is_no_number_as_text() -> None:
    # The engine says what is wrong with these.
    numbers = [float("nan"), float("-inf"), Decimal("nan"), Decimal("inf")]
    assert write(numbers) == '["NaN","-Infinity","NaN","Infinity"]'


def test_says_where_something_unusable_is() -> None:
    with pytest.raises(TypeError) as error:
        write({"items": [{}, {"price": object()}]})
    advice = "Turn it into text, a number, a date, a dictionary or a list. Files have to be bytes."
    assert str(error.value) == f"items[1].price is a object. {advice}"
    with pytest.raises(TypeError, match=r"^logo is a pathlib\.\S+\. Turn"):
        write({"logo": Path("logo.png")})
    # This would be a list of lines otherwise.
    with open(__file__, "rb") as file, pytest.raises(TypeError, match=r"^logo is a _io\.BufferedReader\. Turn"):
        write({"logo": file})
    with pytest.raises(TypeError, match=r"^The data is a object\. Turn"):
        write(object())


def test_writes_values_from_numpy() -> None:
    assert (
        write([np.float64(1.5), np.float32(0.1), np.int64(-7), np.bool_(True), np.str_("a")]) == '[1.5,0.1,-7,true,"a"]'
    )
    dates = [np.datetime64("2026-12-24"), np.datetime64("2026-12-24T14:30:05", "ns")]
    assert write(dates) == '["2026-12-24","2026-12-24T14:30:05.000000000"]'
    assert write({"a": np.array([[1, 2], [3, 4]])}) == '{"a":[[1,2],[3,4]]}'
