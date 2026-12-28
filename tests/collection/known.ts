/** What is special about some files of the collection. */

const pyhanko = 'pyhanko/pyhanko_testing_commons_test_data_data_pdf_'

/** The packages that the locked files come from name these passwords in their own tests. */
export const PASSWORDS = [
  'uhexapdf',
  'asdfzxcv',
  'usersecret',
  'user',
  'user_password',
  'foo',
  'password',
  'openpassword',
  'secret',
  'test',
  'test_user',
  'foobar123',
]

const LOCKED = 'This PDF is locked. To open it, enter its password.'
const LOCKED_DIFFERENTLY = "This PDF is locked in a way that can't be opened here."
const NO_PDF = "This file isn't a PDF, or it's damaged."
const NOTHING_KNOWN = "This is neither a PDF nor a .pdftemplate file, or it's damaged."
const NO_PAGES = "This PDF has no pages, or it's damaged."

/** Files that can't be opened, and what people are told then. */
export const CLOSED: Record<string, string> = {
  // Nobody says what their passwords are.
  'combine_pdf/fixtures_files_sample_encrypted_pdf.pdf': LOCKED,
  'pdf-data-parser/test_data_pdf_helloworld-protected.pdf': LOCKED,
  'pypdf/resources_encryption_rc4-len48.pdf': LOCKED,
  // These need a certificate instead of a password.
  [`${pyhanko}minimal-pubkey-aes256.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-pubkey-rc4.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-pubkey-rc4-envelope.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-pubkey-unknown-envelope-alg.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-two-fields-pubkey-aes256.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-two-fields-pubkey-rc4.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-with-field-pubkey-aes256.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}minimal-with-field-pubkey-rc4.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}pubkey-3des-test.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}pubkey-ecc-test.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}pubkey-rc2-test.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}signed-encrypted-pubkey-with-catalog-ref.pdf`]: LOCKED_DIFFERENTLY,
  // Damaged on purpose.
  [`${pyhanko}minimal-aes256-malformed-perms.pdf`]: LOCKED_DIFFERENTLY,
  [`${pyhanko}broken-objstream2.pdf`]: NO_PDF,
  [`${pyhanko}broken-objstream3.pdf`]: NO_PDF,
  [`${pyhanko}broken-objstream6.pdf`]: NO_PDF,
  [`${pyhanko}circular-xref-chain.pdf`]: NO_PDF,
  [`${pyhanko}xref-malformed-prev.pdf`]: NO_PDF,
  'ocrmypdf/tests_resources_invalid.pdf': NO_PDF,
  'pdftotext/tests_corrupt.pdf': NO_PDF,
  'pdftotext/tests_corrupt_page.pdf': NO_PDF,
  'pikepdf/tests_resources_fuzz_378014596.pdf': NO_PAGES,
  'pikepdf/tests_resources_newline-buffer-test.pdf': NO_PAGES,
  // Something else that is only called PDF.
  'monopoly-core/tests_integration_test_cli_nested_directory_nested.pdf': NOTHING_KNOWN,
  'pdfx/tests_pdfs_invalid.pdf': NOTHING_KNOWN,
  'ocrmypdf/tests_resources_poster.pdf':
    "This PDF has pages that are longer than 5 metres. Pages of this size can't be edited here.",
}

/** Files whose damaged list of pages is read in another way than by PDFium. */
export const OTHER_PAGES = [`${pyhanko}broken-objstream1.pdf`, `${pyhanko}circular-page-tree.pdf`]

/** Files with letters that neither their own fonts nor ours can write. That is said when a PDF is generated. */
export const STRANGE_LETTERS = [
  'pdf2docx/test_samples_demo-table-lattice.pdf',
  'pdf2docx/test_samples_demo-text-unnamed-fonts.pdf',
  'rst2pdf/tests_reference_test_issue_146.pdf',
]

/** Why PDFium shows some files in another way than the PDFs that are made from them. */
export const OTHER_LOOK: Record<string, string> = {
  'pikepdf/tests_resources_form_dd0293.pdf': 'It adds arrows to lists, and frames to boxes that can be ticked.',
  'pypdf/resources_FormTestFromOo.pdf': 'It adds arrows to lists, and frames to boxes that can be ticked.',
  'pypdf/resources_pdflatex-forms.pdf': 'It draws the button itself, although the file has a picture of it.',
  'pypdf/resources_commented-xmp.pdf': 'It draws icons for comments.',
  'pypdf/resources_commented.pdf': 'It draws icons for comments.',
  'pypdf/resources_encryption_r6-cleartext-metadata.pdf': 'It draws icons for comments.',
  'rst2pdf/tests_reference_textannotation.pdf': 'It draws icons for comments.',
  [`${pyhanko}broken-objstream4.pdf`]: "It doesn't find the text, because the file is damaged.",
  [`${pyhanko}minimal-annotless.pdf`]: "It can't draw the page.",
  [`${pyhanko}safedocs_CompactedPDFSyntaxTest.pdf`]: "It doesn't know that the file has its own unit of length.",
}

/** Why some letters are gone when a paragraph gets longer. */
export const LOST_LETTERS: Record<string, string> = {
  'factur-x/tests_fixtures_pdf_invoice_EN16931.pdf': 'They are hidden.',
  'pdfannots/tests_issue46.pdf': 'They are outside of the page.',
  'pdfannots/tests_pr119_caret.pdf': 'They are outside of the page.',
  'pdfx/tests_pdfs_valid.pdf': 'PDFium takes a mathematical sign for a letter, until the PDF says what it is.',
}

/** Files with text on top of other text, where a click can only go to one of them. */
export const OVERLAPPING = [
  'pdf2docx/test_samples_demo-issue-340.pdf',
  'pdf2docx/test_samples_demo-table-lattice.pdf',
  'pdfx/tests_pdfs_valid.pdf',
  'pypdf/resources_FormTestFromOo.pdf',
  'pypdf/resources_pdflatex-forms.pdf',
]
