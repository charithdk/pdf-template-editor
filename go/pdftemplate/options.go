package pdftemplate

import (
	"crypto/rand"
	"slices"
	"time"
)

// A Standard is something that a PDF can meet: PDF/A for archives, PDF/UA for people who use screen readers.
type Standard string

const (
	// PDFA3a is for PDF 1.7.
	PDFA3a Standard = "PDF/A-3a"
	// PDFA4 is for PDF 2.0.
	PDFA4 Standard = "PDF/A-4"
	// PDFA4f is what PDF/A-4 is called with attached files.
	PDFA4f Standard = "PDF/A-4f"
	// PDFUA1 is for PDF 1.7.
	PDFUA1 Standard = "PDF/UA-1"
	// PDFUA2 is for PDF 2.0.
	PDFUA2 Standard = "PDF/UA-2"
)

// A Version is a version of PDF that can be written.
type Version string

const (
	// PDF17 is what almost all programs write and can open.
	PDF17 Version = "1.7"
	// PDF20 is the newest version.
	PDF20 Version = "2.0"
)

// A Permission is something that people can do with a PDF.
type Permission string

const (
	// Print it.
	Print Permission = "print"
	// PrintDraft allows a print, but only of low quality.
	PrintDraft Permission = "print-draft"
	// Copy text and images.
	Copy Permission = "copy"
	// Change the document.
	Change Permission = "change"
	// Comment on it.
	Comment Permission = "comment"
	// FillIn fields, and sign.
	FillIn Permission = "fill-in"
	// ArrangePages allows people to insert, delete and turn pages.
	ArrangePages Permission = "arrange-pages"
)

// A Relationship says what an attached file has to do with the document.
type Relationship string

const (
	// Unspecified says nothing about it.
	Unspecified Relationship = "unspecified"
	// Source means that the document was made from the file.
	Source Relationship = "source"
	// Data means that the file has the data that the document shows.
	Data Relationship = "data"
	// Alternative means that the file says the same in another form, such as an electronic invoice.
	Alternative Relationship = "alternative"
	// Supplement means that the file adds something.
	Supplement Relationship = "supplement"
)

// An Attachment is a file that a PDF carries along, without showing it on its pages.
type Attachment struct {
	// The name that people see, such as "invoice.xml".
	Name    string `json:"name"`
	Content []byte `json:"content"`
	// What the file is, for people who see it in a list.
	Description string `json:"description,omitempty"`
	// What the file has to do with the document. Without it, that is [Unspecified].
	Relationship Relationship `json:"relationship,omitempty"`
	// What kind of file it is, such as "application/pdf". Without it, the ending of the name decides.
	Type string `json:"type,omitempty"`
}

// An Option says how to write a PDF. If the same one is there twice, the last one counts.
type Option func(*options)

type options struct {
	Date            string       `json:"date"`
	Standards       []Standard   `json:"standards,omitempty"`
	Version         Version      `json:"version,omitempty"`
	IncludeTemplate bool         `json:"includeTemplate"`
	Attachments     []Attachment `json:"attachments,omitempty"`
	Password        *string      `json:"password,omitempty"`
	Permissions     []Permission `json:"permissions,omitzero"` // An empty list allows nothing.
	OwnerPassword   *string      `json:"ownerPassword,omitempty"`
	Random          []byte       `json:"random,omitempty"`
}

// WithStandards names the standards that the PDF has to meet.
func WithStandards(standards ...Standard) Option {
	return func(o *options) { o.Standards = standards }
}

// WithVersion chooses the PDF version. Without it, that is 1.7, or what the standards need.
func WithVersion(version Version) Option {
	return func(o *options) { o.Version = version }
}

// WithDate sets when the PDF says it was made. Without it, or with the zero time, that is now. Everything else being equal,
// the same date gives the same file, byte for byte, unless it's locked. Fractions of a second are left out.
func WithDate(date time.Time) Option {
	return func(o *options) {
		if date.IsZero() {
			date = time.Now()
		}
		o.Date = date.UTC().Format("2006-01-02T15:04:05Z")
	}
}

// WithTemplateFile attaches the template file to the PDF. To change the template later, open the PDF in the editor.
func WithTemplateFile() Option {
	return func(o *options) { o.IncludeTemplate = true }
}

// WithAttachments attaches files that only this PDF gets, such as the data of an invoice as XML. PDF/A-4 allows none, but
// PDF/A-4f does.
func WithAttachments(files ...Attachment) Option {
	files = slices.Clone(files)
	for i := range files {
		if files[i].Content == nil {
			files[i].Content = []byte{}
		}
	}
	return func(o *options) { o.Attachments = files }
}

// WithPassword encrypts the PDF with AES-256, and people need this password to open it. PDF/A doesn't allow passwords.
//
// Render refuses an empty password, so that a forgotten setting doesn't lead to a PDF that everybody can open.
func WithPassword(password string) Option {
	return func(o *options) { o.Password = &password }
}

// WithPermissions says what people can do with the PDF. Without it, that is everything. PDF programs follow it, but it's no
// protection against somebody who writes a program of their own.
func WithPermissions(permissions ...Permission) Option {
	permissions = append([]Permission{}, permissions...)
	return func(o *options) { o.Permissions = permissions }
}

// WithOwnerPassword sets a second password. People who open the PDF with it can do everything, whatever [WithPermissions]
// says. Without it, nobody can.
func WithOwnerPassword(password string) Option {
	return func(o *options) { o.OwnerPassword = &password }
}

func choose(given []Option) options {
	var all options
	WithDate(time.Now())(&all)
	for _, option := range given {
		option(&all)
	}
	isLocked := all.Password != nil || all.Permissions != nil || all.OwnerPassword != nil
	if isLocked && all.Random == nil {
		// The engine has no source of random numbers.
		all.Random = make([]byte, 32)
		rand.Read(all.Random)
	}
	return all
}
