from __future__ import annotations

import io
import multiprocessing
import os
import pickle
import re
import zipfile
import zlib
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

import pytest

from pdf_template_engine import Attachment, Input, PdfTemplate, PdfTemplateError
from pdf_template_engine._engine import Engine, pool

FILES = Path(__file__).parents[2] / "parity" / "out"
INVOICE = FILES / "invoice.pdftemplate"
DATE = datetime(2026, 12, 24, 12, tzinfo=timezone.utc)


@pytest.fixture(scope="module")
def template() -> PdfTemplate:
    return PdfTemplate.load(INVOICE)


def test_describes_the_template(template: PdfTemplate) -> None:
    assert template.title == "Invoice"
    names = "invoice.number invoice.date customer.name customer.address items total paid note"
    assert [input.name for input in template.inputs] == names.split()
    assert template.inputs[0] == Input("invoice.number", "text", required=True)
    assert not template.inputs[3].required
    items = template.inputs[4]
    assert items.type == "list"
    fields = {"description": "text", "quantity": "number", "price": "number", "amount": "number"}
    assert {field.name: field.type for field in items.fields} == fields
    assert template.sample["customer"]["name"] == "Harbour Books Ltd"


def test_sample_can_be_changed(template: PdfTemplate) -> None:
    template.sample["customer"]["name"] = "Somebody else"
    assert template.sample["customer"]["name"] == "Harbour Books Ltd"


def test_loads_paths_content_and_open_files(template: PdfTemplate) -> None:
    pdf = template.render(template.sample, date=DATE)
    assert pdf.startswith(b"%PDF-1.7")
    content = INVOICE.read_bytes()
    with open(INVOICE, "rb") as file:
        others = [PdfTemplate.load(str(INVOICE)), PdfTemplate.load(content), PdfTemplate.load(file)]
    with open(INVOICE, encoding="latin-1") as text, pytest.raises(TypeError, match='"rb"'):
        PdfTemplate.load(text)  # type: ignore[arg-type]
    assert all(other.render(other.sample, date=DATE) == pdf for other in others)
    with pytest.raises(FileNotFoundError):
        PdfTemplate.load("there-is-no-such.pdftemplate")


def test_refuses_other_files() -> None:
    with pytest.raises(PdfTemplateError) as error:
        PdfTemplate.load(b"\1\2\3")
    assert error.value.code == "invalid-template"
    assert str(error.value) == "This isn't a .pdftemplate file, or it's damaged."
    assert error.value.problems == ()


def test_refuses_templates_with_damaged_images() -> None:
    damaged = io.BytesIO()
    with zipfile.ZipFile(FILES / "certificate.pdftemplate") as old, zipfile.ZipFile(damaged, "w") as new:
        for name in old.namelist():
            content = old.read(name)
            new.writestr(name, content[:20] if name.startswith("images/") else content)
    with pytest.raises(PdfTemplateError, match=r"^This PNG image is damaged\.$") as error:
        PdfTemplate.load(damaged.getvalue())
    assert error.value.code == "invalid-image"


def test_checks_data_without_making_a_pdf(template: PdfTemplate) -> None:
    assert template.check(template.sample) == ()
    assert str(template.check({})[2]) == "customer.name is missing"
    assert template.check("[]")[0].code == "invalid-data"
    wrong = {**template.sample, "total": float("nan")}
    assert [str(problem) for problem in template.check(wrong)] == ['total must be a number, but it is "NaN"']


def test_says_what_makes_pdfs_hard_to_read(template: PdfTemplate) -> None:
    review = template.review()
    assert review.standards == ("PDF/A-3a", "PDF/A-4", "PDF/A-4f", "PDF/UA-1", "PDF/UA-2")
    assert review.findings == ()

    faults = PdfTemplate.load(FILES / "faults.pdftemplate").review()
    assert faults.standards == ("PDF/A-3a", "PDF/A-4", "PDF/A-4f")
    title = faults.findings[0]
    assert (title.path, title.code, title.level) == ("title", "missing-title", "error")
    assert title.standards == ("PDF/UA-1", "PDF/UA-2")
    faint = [finding for finding in faults.findings if finding.code == "low-contrast"]
    assert all(finding.level == "warning" and finding.suggested_color for finding in faint)
    assert "note" in {finding.style for finding in faint}


def test_works_again_after_a_mistake(template: PdfTemplate) -> None:
    with pytest.raises(PdfTemplateError) as error:
        template.render({})
    assert error.value.code == "invalid-data"
    problem = error.value.problems[2]
    assert (problem.path, problem.code, problem.message) == ("customer.name", "missing", "customer.name is missing")
    assert len(template.render(template.sample)) > 10_000


def test_takes_json(template: PdfTemplate) -> None:
    pdf = template.render(template.sample, date=DATE)
    json = '{"a": "%s"}'
    assert template.check(json % "é") == template.check((json % "é").encode()) == template.check({"a": "é"})
    # Half of a letter that was cut off isn't printed, and is no reason to fail.
    assert template.check(json % "\ud83d") == template.check({})
    assert pdf == template.render(template.sample, date=DATE)


def test_works_in_many_threads_at_once(template: PdfTemplate) -> None:
    letter = PdfTemplate.load(FILES / "letter.pdftemplate")
    with ThreadPoolExecutor(16) as threads:
        pdfs = list(threads.map(lambda one: one.render(one.sample, date=DATE), [template, letter] * 30))
    assert pdfs == [one.render(one.sample, date=DATE) for one in (template, letter)] * 30
    assert len(pool._idle) == pool._processors


def test_locks_each_pdf_with_a_key_of_its_own(template: PdfTemplate) -> None:
    pdfs = [template.render(template.sample, date=DATE, password="secret", permissions=["print"]) for _ in range(2)]
    assert all(b"/Encrypt " in pdf for pdf in pdfs)
    assert pdfs[0] != pdfs[1]


def test_refuses_passwords_that_somebody_forgot(template: PdfTemplate) -> None:
    for name in ("password", "owner_password"):
        with pytest.raises(PdfTemplateError) as error:
            template.render(template.sample, **{name: None})  # type: ignore[arg-type]
        assert error.value.code == "invalid-options"
        assert str(error.value) == f"The option {name} is None. Leave it out if the PDF doesn't need one."


def test_attaches_files(template: PdfTemplate, tmp_path: Path) -> None:
    (tmp_path / "invoice.xml").write_bytes(b"<invoice/>")
    file = Attachment.from_file(tmp_path / "invoice.xml", relationship="alternative")
    assert file == Attachment("invoice.xml", b"<invoice/>", relationship="alternative")
    pdf = template.render(template.sample, date=DATE, attachments=[file])
    assert b"stream\n<invoice/>\nendstream" in pdf
    packed = re.findall(rb"/FlateDecode>>stream\n(.*?)\nendstream", pdf, re.DOTALL)
    assert any(b"/AFRelationship/Alternative" in zlib.decompress(part) for part in packed)
    same = Attachment("invoice.xml", "<invoice/>", relationship="alternative")
    assert template.render(template.sample, date=DATE, attachments=[same]) == pdf


def test_dates_without_a_time_zone_are_local(template: PdfTemplate) -> None:
    here = DATE.astimezone().replace(tzinfo=None)
    assert template.render(template.sample, date=here) == template.render(template.sample, date=DATE)


def test_can_be_sent_to_other_processes(template: PdfTemplate) -> None:
    other = pickle.loads(pickle.dumps(template))
    assert other.render(other.sample, date=DATE) == template.render(template.sample, date=DATE)
    error = pickle.loads(pickle.dumps(PdfTemplateError("invalid-data", "Wrong.")))
    assert (error.code, str(error)) == ("invalid-data", "Wrong.")


@pytest.mark.skipif(not hasattr(os, "fork"), reason="Windows can't do this")
@pytest.mark.filterwarnings("ignore:.*fork.*:DeprecationWarning")
def test_works_in_forked_processes(template: PdfTemplate) -> None:
    pdf = template.render(template.sample, date=DATE)
    # As if other threads were using all engines right now.
    others = [pool._free for _ in range(pool._processors) if pool._free.acquire(blocking=False)]
    process = multiprocessing.get_context("fork").Pool(1)
    try:
        assert process.apply_async(template.render, (template.sample,), {"date": DATE}).get(timeout=20) == pdf
    finally:
        process.terminate()
        for semaphore in others:
            semaphore.release()


def test_replaces_an_engine_that_failed(template: PdfTemplate) -> None:
    used = []

    def fail(engine: Engine) -> None:
        used.append(engine)
        engine.call("engine_free", b"This isn't a reply.")

    with pytest.raises(RuntimeError, match=r"^The PDF engine failed\."):
        pool.use(template._file, fail)
    assert used[0] not in pool._idle
    assert template.render(template.sample, date=DATE).startswith(b"%PDF")


def test_works_without_a_place_for_engines(template: PdfTemplate, monkeypatch: pytest.MonkeyPatch) -> None:
    # A place is lost if Ctrl+C stops a call at a bad moment.
    monkeypatch.setattr(pool, "_idle", [])
    for _ in range(2):
        assert template.render(template.sample, date=DATE).startswith(b"%PDF")
    assert len(pool._idle) == 1
