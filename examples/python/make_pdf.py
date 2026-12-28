"""Fills in a template and writes the PDF."""

import argparse
import sys
from datetime import datetime
from pathlib import Path

from pdf_template_engine import PdfTemplate, PdfTemplateError


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("template", type=Path)
    parser.add_argument("data", type=Path, help="a file with JSON")
    parser.add_argument("pdf", type=Path, help="the file to write")
    parser.add_argument("date", type=read_date, nargs="?", help="when the PDF says it was made: 2026-12-24T12:00:00Z")
    given = parser.parse_args()
    try:
        template = PdfTemplate.load(given.template)
        pdf = template.render(given.data.read_bytes(), date=given.date)
    except PdfTemplateError as error:
        sys.exit(str(error))
    given.pdf.write_bytes(pdf)


def read_date(text: str) -> datetime:
    return datetime.strptime(text, "%Y-%m-%dT%H:%M:%S%z")


if __name__ == "__main__":
    main()
