# Security policy

## Report a problem

Please don't open an issue or a pull request for a security problem, because everybody can read those.

[Report it in private](https://github.com/charithdk/pdf-template-editor/security/advisories/new) instead. On GitHub, this is under "Security", then "Report a vulnerability". Only you and the maintainers can see it there.

These help us most:

- which library and version it is, or which commit
- the smallest template, data, PDF or image that shows the problem
- what happens, and what somebody could do with it

Please use made-up data, not the documents of real people.

We'll answer in the report, tell you there what we find, and name you in the advisory if you like. Please give us time to publish a correction before you write about it in public.

## Versions

Only the newest version gets corrections. Until the first one is published, that is the branch `main`.

## What counts

Templates, data, images and PDFs can come from strangers. So these are security problems:

- A file or data that stops the program around a library, or keeps it busy or uses up memory without a limit.
- A template, pasted content or a PDF that runs code or scripts in the page with the editor.
- A way for a template or data to reach files or the network through a library.
- A PDF with a password whose content can be read without it.
- A way to publish our packages, or to change what is in them, without permission.

The permissions of a PDF, such as not to print it, aren't protection: PDF programs decide themselves whether they follow them. That is how the format works, and not a problem of this library.

If you find a problem in a library that we use, please report it there. Tell us, too, if it can be used through ours. `engine/vendor` has copies with changes of our own, so problems in those belong here.
