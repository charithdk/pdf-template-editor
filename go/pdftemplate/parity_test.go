package pdftemplate

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"
)

// The tests for all languages use the files in this folder. "pnpm parity" makes those in "out".
const parity = "../../parity/"

func readJSON(t *testing.T, path string, value any) {
	t.Helper()
	content, err := os.ReadFile(filepath.FromSlash(parity + path))
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(content, value); err != nil {
		t.Fatal(err)
	}
}

func loadTemplate(t *testing.T, name string) *Template {
	t.Helper()
	template, err := LoadFile(filepath.FromSlash(parity + "out/" + name + ".pdftemplate"))
	if err != nil {
		t.Fatal(err)
	}
	return template
}

type sharedCase struct {
	Name, Template, File string
	Data                 json.RawMessage
	Options              struct {
		Standards       []Standard
		Version         Version
		IncludeTemplate bool
		Attachments     []struct{ Name, Content, Description, Relationship, Type string }
		Password        *string
		Permissions     []Permission
		OwnerPassword   *string
	}
	Review bool
}

// Every library has to make exactly the same PDFs and messages.
func TestSameAsJavaScript(t *testing.T) {
	var list struct {
		Date  time.Time
		Cases []sharedCase
	}
	var expected map[string]any
	readJSON(t, "cases.json", &list)
	readJSON(t, "expected.json", &expected)
	templates := map[string]*Template{}
	for _, one := range list.Cases {
		if templates[one.Template] == nil {
			templates[one.Template] = loadTemplate(t, one.Template)
		}
		t.Run(one.Name, func(t *testing.T) {
			t.Parallel()
			// Both are read from JSON, so that they can be compared.
			var found any
			content, err := json.Marshal(one.run(t, templates[one.Template], list.Date))
			if err != nil {
				t.Fatal(err)
			}
			if err := json.Unmarshal(content, &found); err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(found, expected[one.Name]) {
				t.Errorf("got %v, want %v", found, expected[one.Name])
			}
		})
	}
	if len(list.Cases) != len(expected) {
		t.Errorf("there are %d cases, but %d expected results", len(list.Cases), len(expected))
	}
}

func (c sharedCase) run(t *testing.T, template *Template, date time.Time) map[string]any {
	if c.Review {
		review, err := template.Review()
		if err != nil {
			t.Fatal(err)
		}
		return map[string]any{"review": review}
	}
	data := c.data(t, template)
	problems, checkErr := template.Check(data)
	pdf, err := template.Render(data, c.options(date)...)
	var wrong *Error
	if errors.As(err, &wrong) {
		if wrong.Code == InvalidData && len(wrong.Problems) > 0 && !slices.Equal(problems, wrong.Problems) {
			t.Errorf("Check finds %v, but Render finds %v", problems, wrong.Problems)
		}
		// The others have an empty list.
		problems := append([]Problem{}, wrong.Problems...)
		return map[string]any{"error": map[string]any{"code": wrong.Code, "message": wrong.Message, "problems": problems}}
	}
	if err != nil || checkErr != nil || len(problems) > 0 {
		t.Fatalf("Render: %v, Check: %v, %v", err, checkErr, problems)
	}
	sum := sha256.Sum256(pdf)
	return map[string]any{"sha256": hex.EncodeToString(sum[:])}
}

func (c sharedCase) data(t *testing.T, template *Template) any {
	var text string
	switch {
	case c.File != "":
		content, err := os.ReadFile(filepath.FromSlash(parity + c.File))
		if err != nil {
			t.Fatal(err)
		}
		return content
	case c.Data == nil:
		return template.Sample()
	case json.Unmarshal(c.Data, &text) == nil && strings.HasPrefix(string(c.Data), `"`):
		return text
	default:
		return c.Data
	}
}

func (c sharedCase) options(date time.Time) []Option {
	// Locked PDFs need random numbers. Here they are always the same.
	options := []Option{WithDate(date), func(o *options) { o.Random = slices.Repeat([]byte{7}, 32) }}
	given := c.Options
	if given.Standards != nil {
		options = append(options, WithStandards(given.Standards...))
	}
	if given.Version != "" {
		options = append(options, WithVersion(given.Version))
	}
	if given.IncludeTemplate {
		options = append(options, WithTemplateFile())
	}
	if given.Attachments != nil {
		var files []Attachment
		for _, file := range given.Attachments {
			files = append(files, Attachment{file.Name, []byte(file.Content), file.Description, Relationship(file.Relationship), file.Type})
		}
		options = append(options, WithAttachments(files...))
	}
	if given.Password != nil {
		options = append(options, WithPassword(*given.Password))
	}
	if given.Permissions != nil {
		options = append(options, WithPermissions(given.Permissions...))
	}
	if given.OwnerPassword != nil {
		options = append(options, WithOwnerPassword(*given.OwnerPassword))
	}
	return options
}
