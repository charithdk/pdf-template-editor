// Prints the text of a PDF as Safari and Preview read it.
import Foundation
import PDFKit

guard let document = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])) else {
  fatalError("This PDF can't be opened.")
}
print(document.string ?? "")
