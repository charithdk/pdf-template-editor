package pdftemplate

import (
	"archive/zip"
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"io/fs"
	"math"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"
)

var noon = WithDate(time.Date(2026, 12, 24, 12, 0, 0, 0, time.UTC))

func render(t *testing.T, template *Template, data any, options ...Option) []byte {
	t.Helper()
	pdf, err := template.Render(data, append([]Option{noon}, options...)...)
	if err != nil {
		t.Fatal(err)
	}
	return pdf
}

func mistake(t *testing.T, err error) *Error {
	t.Helper()
	var wrong *Error
	if !errors.As(err, &wrong) {
		t.Fatalf("got the error %v, want an *Error", err)
	}
	return wrong
}

func equal(t *testing.T, got, want any) {
	t.Helper()
	if !reflect.DeepEqual(got, want) {
		t.Errorf("got %v, want %v", got, want)
	}
}

func TestDescribesTheTemplate(t *testing.T) {
	template := loadTemplate(t, "invoice")
	equal(t, template.Title(), "Invoice")
	var names []string
	for _, input := range template.Inputs() {
		names = append(names, input.Name)
	}
	equal(t, strings.Join(names, " "), "invoice.number invoice.date customer.name customer.address items total paid note")
	equal(t, template.Inputs()[0], Input{Name: "invoice.number", Type: TypeText, Required: true})
	equal(t, template.Inputs()[3].Required, false)
	equal(t, template.Inputs()[4].Type, TypeList)
	equal(t, template.Inputs()[4].Fields, []Input{
		{Name: "description", Type: TypeText, Required: true},
		{Name: "quantity", Type: TypeNumber, Required: true},
		{Name: "price", Type: TypeNumber, Required: true},
		{Name: "amount", Type: TypeNumber, Required: true},
	})
}

func TestSampleCanBeChanged(t *testing.T) {
	template := loadTemplate(t, "invoice")
	customer := func() map[string]any { return template.Sample()["customer"].(map[string]any) }
	customer()["name"] = "Somebody else"
	equal(t, customer()["name"], "Harbour Books Ltd")
}

func TestLoadsFilesAndBytes(t *testing.T) {
	path := filepath.FromSlash(parity + "out/invoice.pdftemplate")
	file, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	template, err := Load(file)
	if err != nil {
		t.Fatal(err)
	}
	clear(file)
	pdf := render(t, template, template.Sample())
	if !bytes.HasPrefix(pdf, []byte("%PDF-1.7")) || !bytes.Equal(pdf, render(t, loadTemplate(t, "invoice"), template.Sample())) {
		t.Error("the PDFs are different")
	}
	if _, err := LoadFile("there-is-no-such.pdftemplate"); !errors.Is(err, fs.ErrNotExist) {
		t.Error(err)
	}
}

func TestRefusesOtherFiles(t *testing.T) {
	_, err := Load([]byte{1, 2, 3})
	equal(t, mistake(t, err).Code, InvalidTemplate)
	equal(t, err.Error(), "This isn't a .pdftemplate file, or it's damaged.")
	equal(t, len(mistake(t, err).Problems), 0)
}

func TestRefusesTemplatesWithDamagedImages(t *testing.T) {
	file, err := zip.OpenReader(filepath.FromSlash(parity + "out/certificate.pdftemplate"))
	if err != nil {
		t.Fatal(err)
	}
	defer file.Close()
	var damaged bytes.Buffer
	writer := zip.NewWriter(&damaged)
	for _, entry := range file.File {
		from, _ := entry.Open()
		content, _ := io.ReadAll(from)
		if strings.HasPrefix(entry.Name, "images/") {
			content = content[:20]
		}
		to, _ := writer.Create(entry.Name)
		to.Write(content)
	}
	writer.Close()
	_, err = Load(damaged.Bytes())
	equal(t, mistake(t, err).Code, InvalidImage)
	equal(t, err.Error(), "This PNG image is damaged.")
}

func TestTakesStructsAndJSON(t *testing.T) {
	type customer struct {
		Name string `json:"name"`
	}
	type item struct {
		Description string      `json:"description"`
		Quantity    int         `json:"quantity"`
		Price       json.Number `json:"price"`
		Amount      float64     `json:"amount"`
	}
	type order struct {
		Invoice  map[string]any `json:"invoice"`
		Customer *customer      `json:"customer"`
		Items    []item         `json:"items"`
		Total    float64        `json:"total"`
		Paid     bool           `json:"paid"`
	}
	data := order{
		Invoice:  map[string]any{"number": "2026-0142", "date": time.Date(2026, 12, 22, 0, 0, 0, 0, time.Local)},
		Customer: &customer{"Harbour Books Ltd"},
		Items:    []item{{"Poster, A2", 12, "9.50", 114}},
		Total:    114,
	}
	const text = `{
		"invoice": { "number": "2026-0142", "date": "2026-12-22" }, "customer": { "name": "Harbour Books Ltd" },
		"items": [{ "description": "Poster, A2", "quantity": 12, "price": 9.50, "amount": 114 }], "total": 114, "paid": false
	}`
	template := loadTemplate(t, "invoice")
	pdf := render(t, template, data)
	for _, same := range []any{&data, text, []byte(text), json.RawMessage(text)} {
		if !bytes.Equal(pdf, render(t, template, same)) {
			t.Errorf("%T gives another PDF", same)
		}
	}
}

func TestChecksDataWithoutMakingAPDF(t *testing.T) {
	template := loadTemplate(t, "invoice")
	check := func(data any) []Problem {
		t.Helper()
		problems, err := template.Check(data)
		if err != nil {
			t.Fatal(err)
		}
		return problems
	}
	equal(t, len(check(template.Sample())), 0)
	equal(t, check(map[string]any{})[2], Problem{"customer.name", "missing", "customer.name is missing"})
	equal(t, check("[]")[0].Code, "invalid-data")
	equal(t, check(nil)[0].Code, "invalid-data")
	// JSON doesn't have this number.
	_, err := template.Check(map[string]any{"total": math.NaN()})
	equal(t, err.Error(), "the data can't be turned into JSON: json: unsupported value: NaN")
	_, renderErr := template.Render(map[string]any{"total": math.NaN()})
	equal(t, renderErr.Error(), err.Error())
}

func TestSaysWhatMakesPDFsHardToRead(t *testing.T) {
	review, err := loadTemplate(t, "invoice").Review()
	if err != nil {
		t.Fatal(err)
	}
	equal(t, review.Standards, []Standard{PDFA3a, PDFA4, PDFA4f, PDFUA1, PDFUA2})
	equal(t, len(review.Findings), 0)

	review, err = loadTemplate(t, "faults").Review()
	if err != nil {
		t.Fatal(err)
	}
	equal(t, review.Standards, []Standard{PDFA3a, PDFA4, PDFA4f})
	title := review.Findings[0]
	equal(t, []any{title.Path, title.Code, title.Level}, []any{"title", "missing-title", LevelError})
	equal(t, title.Standards, []Standard{PDFUA1, PDFUA2})
	isFaintNote := func(f Finding) bool {
		return f.Code == "low-contrast" && f.Level == LevelWarning && f.SuggestedColor != "" && f.Style == "note"
	}
	if !slices.ContainsFunc(review.Findings, isFaintNote) {
		t.Errorf("%v has no faint note", review.Findings)
	}
}

func TestWorksAgainAfterAMistake(t *testing.T) {
	template := loadTemplate(t, "invoice")
	_, err := template.Render(map[string]any{})
	equal(t, mistake(t, err).Code, InvalidData)
	equal(t, mistake(t, err).Problems[2], Problem{"customer.name", "missing", "customer.name is missing"})
	render(t, template, template.Sample())
}

func TestWorksInManyGoroutinesAtOnce(t *testing.T) {
	templates := []*Template{loadTemplate(t, "invoice"), loadTemplate(t, "letter")}
	var expected [][]byte
	for _, template := range templates {
		expected = append(expected, render(t, template, template.Sample()))
	}
	var all sync.WaitGroup
	for i := range 60 {
		all.Go(func() {
			template := templates[i%2]
			if pdf, err := template.Render(template.Sample(), noon); err != nil || !bytes.Equal(pdf, expected[i%2]) {
				t.Errorf("run %d gives another PDF: %v", i, err)
			}
		})
	}
	all.Wait()
	equal(t, len(engines.idle), cap(engines.free))
}

func TestLocksEachPDFWithAKeyOfItsOwn(t *testing.T) {
	template := loadTemplate(t, "invoice")
	first := render(t, template, template.Sample(), WithPassword("secret"), WithPermissions(Print))
	if !bytes.Contains(first, []byte("/Encrypt ")) {
		t.Error("the PDF isn't locked")
	}
	if bytes.Equal(first, render(t, template, template.Sample(), WithPassword("secret"), WithPermissions(Print))) {
		t.Error("two PDFs have the same key")
	}
	if !bytes.Contains(render(t, template, template.Sample(), WithPermissions()), []byte("/Encrypt ")) {
		t.Error("without any permission, the PDF isn't locked")
	}
}

func TestRefusesPasswordsThatSomebodyForgot(t *testing.T) {
	template := loadTemplate(t, "invoice")
	forgotten := os.Getenv("THERE_IS_NO_SUCH_SETTING")
	for want, option := range map[string]Option{
		"The password is empty.":       WithPassword(forgotten),
		"The owner password is empty.": WithOwnerPassword(forgotten),
	} {
		_, err := template.Render(template.Sample(), WithPassword("secret"), option)
		equal(t, mistake(t, err).Code, InvalidOptions)
		equal(t, err.Error(), want)
	}
}

func TestAttachesFiles(t *testing.T) {
	template := loadTemplate(t, "invoice")
	file := Attachment{Name: "invoice.xml", Content: []byte("<invoice/>"), Relationship: Alternative}
	pdf := render(t, template, template.Sample(), WithAttachments(file, Attachment{Name: "empty.txt"}))
	for _, want := range []string{"stream\n<invoice/>\nendstream", "stream\n\nendstream"} {
		if !bytes.Contains(pdf, []byte(want)) {
			t.Errorf("the PDF doesn't have %q", want)
		}
	}
}

func TestDatesCanHaveAnyTimeZone(t *testing.T) {
	template := loadTemplate(t, "invoice")
	date := time.Date(2026, 12, 24, 21, 0, 0, 3, time.FixedZone("Tokyo", 9*60*60))
	if !bytes.Equal(render(t, template, template.Sample()), render(t, template, template.Sample(), WithDate(date))) {
		t.Error("the same moment gives another PDF")
	}
	if forgotten := choose([]Option{WithDate(time.Time{})}).Date; forgotten < "2026" {
		t.Errorf("without a date, the PDF says it was made at %s", forgotten)
	}
}

func TestReplacesAnEngineThatFailed(t *testing.T) {
	template := loadTemplate(t, "invoice")
	// Afterwards, it reads a reply from the address 0.
	_, err := engines.call(template, "engine_free", []byte("This isn't a reply."))
	if err == nil || !strings.HasPrefix(err.Error(), "the PDF engine failed.") {
		t.Errorf("got the error %v", err)
	}
	if e := engines.take(template); e != nil && e.template == template {
		t.Error("the engine is still there")
	} else {
		engines.giveBack(e)
	}
	render(t, template, template.Sample())
}
