// Make-pdf fills in a template and writes the PDF.
package main

import (
	"fmt"
	"os"
	"time"

	"github.com/charithdk/pdf-template-editor/go/pdftemplate"
)

func main() {
	if len(os.Args) < 4 || len(os.Args) > 5 {
		fmt.Fprintln(os.Stderr, "Give it a template, the data as JSON, the PDF to write and, if you like, its date.")
		os.Exit(2)
	}
	if err := run(os.Args[1], os.Args[2], os.Args[3], os.Args[4:]); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(templatePath, dataPath, pdfPath string, date []string) error {
	template, err := pdftemplate.LoadFile(templatePath)
	if err != nil {
		return err
	}
	data, err := os.ReadFile(dataPath)
	if err != nil {
		return err
	}
	var options []pdftemplate.Option
	if len(date) > 0 {
		made, err := time.Parse(time.RFC3339, date[0])
		if err != nil {
			return err
		}
		options = append(options, pdftemplate.WithDate(made))
	}
	pdf, err := template.Render(data, options...)
	if err != nil {
		return err
	}
	return os.WriteFile(pdfPath, pdf, 0o644)
}
