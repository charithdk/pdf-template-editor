"""Makes PDFs from templates that people write with pdf-template-editor.

    from pdf_template_engine import PdfTemplate

    template = PdfTemplate.load("invoice.pdftemplate")
    pdf = template.render({"customer": {"name": "Harbour Books Ltd"}})

The help of `PdfTemplate.render` explains the data and the options.
"""

from ._error import ErrorCode, PdfTemplateError, Problem
from ._template import PdfTemplate
from ._types import Attachment, Finding, Input, InputType, Permission, Relationship, Review, Standard, Version

__all__ = [
    "Attachment",
    "ErrorCode",
    "Finding",
    "Input",
    "InputType",
    "PdfTemplate",
    "PdfTemplateError",
    "Permission",
    "Problem",
    "Relationship",
    "Review",
    "Standard",
    "Version",
]
