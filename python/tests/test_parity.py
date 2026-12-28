"""Every library has to make exactly the same PDFs and messages. ``pnpm parity`` makes the template files."""

from __future__ import annotations

import dataclasses
import hashlib
import json
from datetime import datetime
from decimal import Decimal
from functools import cache
from pathlib import Path
from typing import Any

import pytest

from pdf_template_engine import Attachment, PdfTemplate, PdfTemplateError, Problem

FOLDER = Path(__file__).parents[2] / "parity"
LIST = json.loads((FOLDER / "cases.json").read_text("utf-8"), parse_float=Decimal)
EXPECTED = json.loads((FOLDER / "expected.json").read_text("utf-8"))

load = cache(lambda name: PdfTemplate.load(FOLDER / "out" / f"{name}.pdftemplate"))


@pytest.mark.parametrize("case", LIST["cases"], ids=lambda case: case["name"])
def test_same_result_as_javascript(case: dict[str, Any], monkeypatch: pytest.MonkeyPatch) -> None:
    # Locked PDFs need random numbers. Here they are always the same.
    monkeypatch.setattr("secrets.token_bytes", lambda count: bytes([7]) * count)
    template = load(case["template"])
    if "review" in case:
        review = template.review()
        found: Any = {"review": {"standards": review.standards, "findings": [describe(f) for f in review.findings]}}
    else:
        found = run(template, case)
    assert json.loads(json.dumps(found)) == EXPECTED[case["name"]]


def run(template: PdfTemplate, case: dict[str, Any]) -> dict[str, Any]:
    data = (FOLDER / case["file"]).read_text("utf-8") if "file" in case else case.get("data", template.sample)
    names = {"includeTemplate": "include_template", "ownerPassword": "owner_password"}
    options = {names.get(name, name): value for name, value in case.get("options", {}).items()}
    if "attachments" in options:
        options["attachments"] = [Attachment(**file) for file in options["attachments"]]
    try:
        problems = template.check(data)
    except PdfTemplateError:
        problems = None  # Both refuse templates with a fault.
    try:
        pdf = template.render(data, date=datetime.fromisoformat(LIST["date"].replace("Z", "+00:00")), **options)
    except PdfTemplateError as error:
        if error.code == "invalid-data" and error.problems:
            assert error.problems == problems
        found = [describe(problem) for problem in error.problems]
        return {"error": {"code": error.code, "message": str(error), "problems": found}}
    assert problems == ()
    return {"sha256": hashlib.sha256(pdf).hexdigest()}


def describe(problem: Problem) -> dict[str, Any]:
    names = {"also_at": "alsoAt", "suggested_color": "suggestedColor"}
    values = dataclasses.asdict(problem).items()
    # The others only say something if there is something to say.
    always = {"path", "code", "message", "level", "standards"}
    return {names.get(name, name): value for name, value in values if value or name in always}
