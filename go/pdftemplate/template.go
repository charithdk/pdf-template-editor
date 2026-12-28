// Package pdftemplate makes PDFs from templates that people write in pdf-template-editor, an editor that works like Word.
//
// LoadFile opens a template, and [Template.Render] fills it in:
//
//	template, err := pdftemplate.LoadFile("invoice.pdftemplate")
//	if err != nil {
//		return err
//	}
//	pdf, err := template.Render(map[string]any{
//		"customer": map[string]any{"name": "Harbour Books Ltd"},
//	})
package pdftemplate

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"slices"
)

// A Template can be filled in. Load it once and keep it, because loading takes longer than making a PDF. Any number of
// goroutines can use it at once.
type Template struct {
	file   []byte
	title  string
	inputs []Input
	sample []byte
}

// LoadFile opens a .pdftemplate file. It returns an [*Error] if the file isn't a template, is damaged or needs a newer
// version of this package.
func LoadFile(path string) (*Template, error) {
	file, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	return load(file)
}

// Load opens a template from the content of its file. It returns an [*Error] if that isn't a template, is damaged or needs
// a newer version of this package.
func Load(file []byte) (*Template, error) {
	return load(bytes.Clone(file))
}

func load(file []byte) (*Template, error) {
	template := &Template{file: file}
	var info struct {
		Title  string
		Inputs []Input
		Sample json.RawMessage
	}
	if err := engines.read(&info, template, "info"); err != nil {
		return nil, err
	}
	template.title, template.inputs, template.sample = info.Title, info.Inputs, info.Sample
	return template, nil
}

// Title returns the title of the PDFs that the template makes.
func (t *Template) Title() string {
	return t.title
}

// Inputs returns what the template needs.
func (t *Template) Inputs() []Input {
	return slices.Clone(t.inputs)
}

// Sample returns a complete example of the data. Each time, this is a new copy, which you can change. The numbers in it are
// of the type [json.Number].
func (t *Template) Sample() map[string]any {
	var sample map[string]any
	decoder := json.NewDecoder(bytes.NewReader(t.sample))
	decoder.UseNumber()
	if err := decoder.Decode(&sample); err != nil {
		panic(fmt.Sprintf("the sample can't be read: %v", err)) // The engine wrote it.
	}
	return sample
}

// Render fills in the template and returns the PDF.
//
// The data has a value for each input. It can be a map, a struct, or anything else that [json.Marshal] turns into an
// object. A string, a []byte and a [json.RawMessage] are JSON already. Besides text and numbers, values can be booleans, a
// [time.Time], a []byte with the content of a PNG, JPEG or SVG file, other maps and structs, and slices.
//
// If something is missing or wrong in the data, Render returns an [*Error] that lists everything to fix.
func (t *Template) Render(data any, options ...Option) ([]byte, error) {
	content, err := toJSON(data)
	if err != nil {
		return nil, err
	}
	choices, err := json.Marshal(choose(options))
	if err != nil {
		return nil, err
	}
	return engines.call(t, "render", content, choices)
}

// Check lists everything that is missing or wrong in the data, without making a PDF. If nothing is, the list is empty.
//
// It only returns an error if the data can't be turned into JSON, or if the template can't make any PDF at all.
func (t *Template) Check(data any) ([]Problem, error) {
	content, err := toJSON(data)
	if err != nil {
		return nil, err
	}
	var problems []Problem
	err = engines.read(&problems, t, "check_data", content)
	return problems, err
}

// Review says which standards PDFs from this template can meet, and lists what stands in the way of the others or makes the
// PDFs hard to read for some people. It looks at the pages with the sample data.
func (t *Template) Review() (Review, error) {
	var review Review
	err := engines.read(&review, t, "review")
	return review, err
}

func toJSON(data any) ([]byte, error) {
	switch data := data.(type) {
	case string:
		return []byte(data), nil
	case []byte:
		return data, nil
	case json.RawMessage:
		return data, nil
	}
	content, err := json.Marshal(data)
	if err != nil {
		return nil, fmt.Errorf("the data can't be turned into JSON: %w", err)
	}
	return content, nil
}
