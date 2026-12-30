# Writing templates

This guide is for people who write templates in the editor. Text, tables and pictures work as in Word. What makes a document a template is that some parts of it change from one PDF to the next.

![A template for a customer's orders. Purple lines mark what repeats, and orange ones what is only there sometimes. The panel on the right lists all inputs.](orders.png)

## Inputs

An input is a value that changes, such as the name of a customer. The panel on the right lists the inputs of the template.

- **Add one.** Choose "Add input", give it a name and choose its type. The sample is what you see on the page while you write.
- **Put it on the page.** Click where it should be, and choose "Insert" next to its name. It then looks like the text around it.
- **Make one from what is there.** Select some text, such as the name in an old letter, and choose "Make the selected text an input". The text becomes the sample. If it's an amount, a percentage or a date, the input becomes a number or a date that is printed in the same way. This also works with images.

| Type | Use it for |
|---|---|
| Text | Names, addresses, numbers of invoices and everything else that is printed as it is |
| Number | Amounts and quantities |
| Date | Days, with or without a time |
| Yes or no | Answers, for example to show something only to members |
| Image | Photos, logos and signatures |
| List | Several things of the same kind, such as the items of an invoice |

If you turn on "Required", there can't be a PDF without this value. Dots in names make groups: `customer.name` and `customer.city` belong together in the data.

With "Input names" at the top right, the pages show the names in place of the samples.

## How numbers and dates look

Click on a number, a date or an answer on the page, and open "Format". The menu shows the sample in the usual ways, such as money with the currency that you choose. "Your own format" has everything else: how many decimals there are, what stands in front, or how amounts below zero look.

The format belongs to this place on the page. So the same date can be "Thursday, 24 December 2026" at the top and "24/12/2026" in a table.

## What is only there sometimes

Click into a paragraph or a row of a table, or select some words, and open "Show if". Choose an input and what has to be true, such as "discount is more than 0" or "paid is no". If you need more than one condition, choose "Add another".

If this could be about several things, such as the row or the whole table, the field "What" lets you choose.

While you write, everything is shown. Orange lines, and dotted ones under words, mark what has a condition. In a PDF, whatever follows moves up, as if the part had never been there.

## What repeats

An invoice has any number of items. For that, add an input of the type "List" and give it fields, such as a name and a price.

- **Rows of a table.** Choose "Insert table" next to the list. The table gets a row that repeats, with a column for each field. If you already have a table with examples, click into one of its rows and choose "Make a list". The rows become one that repeats, and what was in them becomes the sample data.
- **Everything else.** Select the paragraphs, tables and images that belong together, open "Repeat" and choose the list. You can start each entry on a new page, for example to make a letter for everybody in the list, and you can number the entries.
- **Lists in lists.** A list can have another list as a field, such as orders that have items. Repeat a part for the orders, and in it a row for the items.

The pages show what repeats only once, with the first entry of the sample data. A purple line marks it.

## Images from the data

Insert an input of the type "Image", and drag the corners to the size that the images should have. They can have other proportions, so choose in the toolbar whether all of the image is shown or whether it fills its room.

If an image is missing in the data, its room stays empty. If the text should move up instead, use "Show if" with the comparison "is there".

Charts can also come from the data. If your program makes them as SVG images, they are sharp at every size. Let their text use a font of the template.

## Headers and footers

What is in the header or footer is printed on every page. Double-click at the top or bottom of a page to write there, or choose "Header" or "Footer" above the pages. The text of the page turns pale then.

![The header of a letter while somebody writes in it. The name of the company is on the left and the date on the right. A box with the words "Write here" is in the middle.](header.png)

Every line has three places for text: on the left, in the middle and on the right. The boxes with "Write here" show which of them are still free. Click on one and write, or go there with the Tab key. The buttons for the alignment move a text to another of these places.

**Page numbers.** Choose "Page numbers" above the pages. The window shows how they can look, such as "Page 1 of 5", and six places for them. Click on one of these, and every page has its number there. You can leave out the first page. The numbers can also be letters or Roman numerals, and start at another one than 1. The same window changes them later, or removes them.

While you write in a header or footer, there is one more row of tools:

- **Page number** and **Number of pages** are for words of your own, such as "Invoice 17, page 2". Both are filled in on every page.
- **Different first page** gives the first page a header and footer of its own, or none.
- **Different odd and even pages** is for documents that are printed on both sides of the paper, such as booklets. The odd pages lie on the right there and the even ones on the left. To have only the page numbers at the outer side of both, tick "On even pages at the other side" in the window "Page numbers".
- **First page**, **Odd pages**, **Even pages** and **Other pages** lead from one to the other. If your sample data fills too few pages for that, you see an empty one.
- **Header from top** and **Footer from bottom** say how far they are from the edge of the paper. When they get higher, the text makes room for them.

Everything else works as in the text, such as inputs, images and "Show if". For a logo beside an address with several lines, insert a table with one row, and take its lines away in the window "Layout".

To go back, click into the text, press Esc or choose "Close header and footer". The arrows next to "Header" and "Footer" have commands that remove them.

## Forms

People can fill in some parts of a PDF themselves, in the program that shows it. For that, choose "Insert a form field": a text field, one for a long text, a check box, a radio button, a dropdown, or a box for a digital signature.

- **Labels.** Everybody has to know what to fill in, also people who can't see the page. The editor takes the text beside the field: what is in front of it or above it, or what follows a check box. "Settings of the field" shows which text that is. If it's the wrong one, write a better one there.
- **Radio buttons.** A new one that you put next to another belongs to the same question, and people can only choose one of them. The text behind each button is its answer.
- **What is already in it.** Choose "Insert" next to an input while the field is selected. The field then starts with the value from the data, such as the customer's name, and people can still change it.
- **Fields that repeat.** In a part that repeats, every entry gets fields of its own.

Fields can't be in headers and footers.

## Existing PDFs

You can open a PDF from another program and change it like any other document. Make inputs from what should change, and use "Make a list" in its tables. If something gets longer, everything below it moves down.

The menu "Page" adds and deletes pages, and "Text block" helps where the editor didn't recognise which lines belong together. [Not everything is possible with PDFs](../packages/pdf-template-editor/README.md#existing-pdfs).

## What else belongs to the PDF

The tab "Document" on the right has settings for the whole PDF:

- **Properties.** PDF programs show the title of each PDF in place of the file's name. It can have inputs, such as "Invoice {number}". The author, a subject and keywords help people to find it later.
- **Bookmarks.** The headings make a list at the side of the PDF that leads to each of them. You can decide whether it's open from the start.
- **Attached files.** Every PDF then has these files inside, such as your terms and conditions.

## PDFs that everybody can read

Some people can't see a PDF and let a program read it to them, others don't see faint colours. The tab "Checks" lists what would stop them, and also other mistakes, such as letters that a font doesn't have. Click on a line to see the place and what helps. It also says whether your PDFs can meet the standards for archives (PDF/A) and for screen readers (PDF/UA), which some customers and authorities ask for.

![A template with many mistakes, and the tab "Checks" on the right. "No description" is chosen, so the image is selected on the page, and there is a field for what it shows.](checks.png)

You can avoid most of it while you write:

- Give the document a title.
- Describe each image in a sentence that says what is important about it. If it's there only because it looks nice, turn on "Only decoration".
- Use the styles for headings instead of making some text large and bold. People jump from heading to heading.
- Turn on "Heading row" for tables. If a table only puts things next to each other, say so in the window "Layout".
- Don't put anything important only into the header or footer. Programs don't read those out, because they would do it on every page.

At the end of the tab, "Reading order" shows in which order everything is read. If the words around an image come before those they belong to, change it there.

## Without a mouse

Everything in the editor also works with the keyboard. F1 shows all shortcuts. These help to get around:

| Keys | |
|---|---|
| Ctrl+F6, on a Mac ⌘F6 | Go to the next part of the editor: the tools, the text, the line below it, and the panel |
| Alt+F10, on a Mac ⌥F10 | Go to the tools, first to those for what is selected |
| Ctrl+Alt+5, on a Mac ⌥⌘5 | Select the next image, shape, barcode or field. Tab goes on to the one after it. |
| Tab and Shift+Tab | In a header or footer, go to the middle and the end of the line, and back |
| Esc | Go back to the text |

The arrow keys move a selected object that has a place of its own on the page. "Size and spacing" has its position in numbers, and "Layout" the width of a column. Screen readers read the text in the lines of the page, and say what each command has changed.

## Before you use a template

Look at the tab "Checks", and try the template with unusual data:

- names and texts that are much longer than usual
- a list with only one entry, and one with so many that the table goes on to the next page
- nothing in all inputs that aren't required
- names in other scripts, if you have customers in other countries. If a font doesn't have a letter, you get a message when the PDF is made. Then choose another font.

Fill in a form in the programs that your customers use, because they show fields in different ways.
