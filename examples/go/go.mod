module example

go 1.25.0

require github.com/charithdk/pdf-template-editor/go/pdftemplate v1.0.0

require (
	github.com/tetratelabs/wazero v1.12.0 // indirect
	golang.org/x/sys v0.44.0 // indirect
)

// In this repository, the example uses the package next to it. Leave this line out elsewhere.
replace github.com/charithdk/pdf-template-editor/go/pdftemplate => ../../go/pdftemplate
