package pdftemplate

import (
	"bytes"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
)

// What the README shows has to work.
func TestCodeInTheReadme(t *testing.T) {
	readme := string(readFile(t, "README.md"))
	parts := regexp.MustCompile("(?s)```go\r?\n(.*?)```").FindAllStringSubmatch(readme, -1)
	if len(parts) != 2 {
		t.Fatalf("there are %d parts with code", len(parts))
	}
	folder := t.TempDir()
	copyFile(t, parity+"out/readme.pdftemplate", folder+"/invoice.pdftemplate")
	copyFile(t, parity+"images/logo.png", folder+"/logo.png")

	runGo(t, folder, parts[0][1])
	pdf := readFile(t, folder+"/invoice.pdf")
	// The sample is the same data. The two PDFs only differ near their ends, where the time is.
	template := loadTemplate(t, "readme")
	if !bytes.Equal(pdf[:20_000], render(t, template, template.Sample())[:20_000]) {
		t.Error("the program makes another PDF")
	}

	output := runGo(t, folder, `package main

import (
	"fmt"
	"log"

	"github.com/charithdk/pdf-template-editor/go/pdftemplate"
)

func main() {
	template, err := pdftemplate.LoadFile("invoice.pdftemplate")
	if err != nil {
		log.Fatal(err)
	}
	data := `+"`"+`{
		"customer": { "name": "Ada Lovelace" },
		"items": [{ "name": "Pen", "price": 1 }, { "name": "Ink", "price": 2 }, { "name": "Paper" }]
	}`+"`\n"+parts[1][1]+"}\n")
	if !strings.Contains(parts[1][1], "// "+output) {
		t.Errorf("the program prints %q", output)
	}
}

// This code is on the demo's page "Use elsewhere".
func TestCodeOfTheDemo(t *testing.T) {
	for _, name := range []string{"open", "locked"} {
		t.Run(name, func(t *testing.T) {
			code, folder := parity+"out/code/"+name, t.TempDir()
			copyFile(t, code+"/invoice.pdftemplate", folder+"/invoice.pdftemplate")
			copyFile(t, code+"/invoice.json", folder+"/invoice.json")
			t.Setenv("PDF_PASSWORD", "secret")
			runGo(t, folder, string(readFile(t, code+"/code.go")))
			pdf := readFile(t, folder+"/invoice.pdf")
			// Locked PDFs are different every time.
			if name == "open" && !bytes.Equal(pdf, readFile(t, code+"/invoice.pdf")) {
				t.Error("the program makes another PDF")
			}
			if name == "locked" && !bytes.Contains(pdf, []byte("/Encrypt")) {
				t.Error("the PDF isn't locked")
			}
		})
	}
}

func readFile(t *testing.T, path string) []byte {
	t.Helper()
	content, err := os.ReadFile(filepath.FromSlash(path))
	if err != nil {
		t.Fatal(err)
	}
	return content
}

func copyFile(t *testing.T, from, to string) {
	t.Helper()
	if err := os.WriteFile(filepath.FromSlash(to), readFile(t, from), 0o644); err != nil {
		t.Fatal(err)
	}
}

// runGo compiles a program with this package, and runs it in a folder.
func runGo(t *testing.T, folder, code string) string {
	t.Helper()
	file, program := filepath.Join(folder, "main.go"), filepath.Join(folder, "program.exe")
	if err := os.WriteFile(file, []byte(code), 0o644); err != nil {
		t.Fatal(err)
	}
	if output, err := exec.Command("go", "build", "-o", program, file).CombinedOutput(); err != nil {
		t.Fatalf("%v: %s", err, output)
	}
	command := exec.Command(program)
	command.Dir = folder
	output, err := command.CombinedOutput()
	if err != nil {
		t.Fatalf("%v: %s", err, output)
	}
	return string(output)
}
