"""What the README and the demo show has to work."""

from __future__ import annotations

import re
import runpy
import shutil
from pathlib import Path

import pytest

from pdf_template_engine import PdfTemplate

PYTHON = Path(__file__).parents[1]
PARITY = PYTHON.parent / "parity"


def test_code_in_the_readme(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    readme = (PYTHON / "README.md").read_text("utf-8")
    parts = re.findall(r"^```python\n(.*?)^```", readme, re.DOTALL | re.MULTILINE)
    shutil.copy(PARITY / "out" / "readme.pdftemplate", tmp_path / "invoice.pdftemplate")
    shutil.copy(PARITY / "images" / "logo.png", tmp_path)
    monkeypatch.chdir(tmp_path)
    for name, code in zip(("render.py", "check.py"), parts, strict=True):
        Path(name).write_text(code, "utf-8")

    runpy.run_path("render.py")
    template = PdfTemplate.load("invoice.pdftemplate")
    # The sample is the same data. The two PDFs only differ near their ends, where the time is.
    assert Path("invoice.pdf").read_bytes()[:20_000] == template.render(template.sample)[:20_000]

    items = [{"name": "Pen", "price": 1}, {"name": "Ink", "price": 2}, {"name": "Paper"}]
    runpy.run_path("check.py", {"template": template, "data": {"customer": {"name": "Ada Lovelace"}, "items": items}})
    assert f"# {capsys.readouterr().out}" in parts[1]


@pytest.mark.parametrize("name", ["open", "locked"])
def test_code_of_the_demo(name: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """This code is on the demo's page "Use elsewhere"."""
    code = PARITY / "out" / "code" / name
    for file in ("invoice.pdftemplate", "invoice.json"):
        shutil.copy(code / file, tmp_path)
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("PDF_PASSWORD", "secret")
    runpy.run_path(str(code / "code.py"))
    pdf = Path("invoice.pdf").read_bytes()
    if name == "open":
        assert pdf == (code / "invoice.pdf").read_bytes()
    else:
        # Locked PDFs are different every time.
        assert b"/Encrypt" in pdf
