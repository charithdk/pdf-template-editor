package pdftemplate

// An InputType says what the data has to contain for an input.
type InputType string

const (
	// TypeText is any text or number.
	TypeText InputType = "text"
	// TypeNumber is a number, or a text such as "1234.50".
	TypeNumber InputType = "number"
	// TypeDate is a date with or without a time, or a text such as "2026-12-24".
	TypeDate InputType = "date"
	// TypeBoolean is true or false.
	TypeBoolean InputType = "boolean"
	// TypeImage is the content of a PNG, JPEG or SVG file as a []byte or Base64, the text of an SVG file, or the name of an
	// image in the template.
	TypeImage InputType = "image"
	// TypeList is a list of maps or structs, which have a value for each of the fields.
	TypeList InputType = "list"
)

// An Input is something that the template needs from the data.
type Input struct {
	// Dots group values: "customer.name" is the entry "name" of the object "customer" in the data.
	Name string `json:"name"`
	// The type of its value.
	Type InputType `json:"type"`
	// Whether there has to be a value. A required list needs at least one entry.
	Required bool `json:"required"`
	// What each entry of a list contains. It's empty for other types.
	Fields []Input `json:"fields,omitempty"`
}

// An ErrorCode says what kind of thing is wrong.
type ErrorCode string

const (
	// InvalidTemplate means that the file isn't a usable template.
	InvalidTemplate ErrorCode = "invalid-template"
	// UnsupportedTemplate means that the template needs a newer version of this package.
	UnsupportedTemplate ErrorCode = "unsupported-template"
	// InvalidData means that the data doesn't fit the template's inputs.
	InvalidData ErrorCode = "invalid-data"
	// InvalidFont means that a font can't be used.
	InvalidFont ErrorCode = "invalid-font"
	// InvalidImage means that an image in the template can't be used.
	InvalidImage ErrorCode = "invalid-image"
	// InvalidOptions means that the options don't make sense.
	InvalidOptions ErrorCode = "invalid-options"
)

// An Error says that something is wrong with a template, its data or the options.
type Error struct {
	Code ErrorCode `json:"code"`
	// Everything that a log file needs, as English sentences.
	Message string `json:"message"`
	// Everything that has to be fixed, for example to show each message next to a field. It's empty if the message is about
	// the whole file or all of the data.
	Problems []Problem `json:"problems,omitempty"`
}

// Error returns the message.
func (e *Error) Error() string {
	return e.Message
}

// A Problem is one thing to fix.
type Problem struct {
	// Where it is: "items[2].price" in data, "body[4].rows[1]" in a template.
	Path string `json:"path"`
	// What is wrong. In data, that is "missing", "wrong-type", "bad-image", "missing-letter", "bad-barcode", "bad-value" or
	// "too-long".
	Code string `json:"code"`
	// What is wrong as an English sentence, without a full stop at its end.
	Message string `json:"message"`
}

// A Level says how bad a [Finding] is.
type Level string

const (
	// LevelError means that the template can't make a PDF that meets the standards of the finding, or none at all if it has
	// no standards.
	LevelError Level = "error"
	// LevelWarning means that it can, but either not with all data, if the finding has standards, or some people have
	// trouble with the PDF.
	LevelWarning Level = "warning"
)

// A Finding is something in a template that should be better.
type Finding struct {
	Problem
	Level Level `json:"level"`
	// The standards that it's about. If there are none, it's about all PDFs.
	Standards []Standard `json:"standards"`
	// More places with the same problem. The first one is in Path.
	AlsoAt []string `json:"alsoAt,omitempty"`
	// For text that is hard to read: the nearest shade of its colour that is easy to read, such as "#757575".
	SuggestedColor string `json:"suggestedColor,omitempty"`
	// The style that this colour comes from, if text in this style is hard to read everywhere.
	Style string `json:"style,omitempty"`
}

// A Review says what the PDFs from a template are like.
type Review struct {
	// The standards that they can meet. For [PDFA4f], they also need at least one attached file.
	Standards []Standard `json:"standards"`
	// What stands in the way of the others, and what makes the PDFs hard to read for some people. The worst is first.
	Findings []Finding `json:"findings"`
}
