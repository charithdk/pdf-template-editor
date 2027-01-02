# Releasing

The workflow [Release](../.github/workflows/release.yml) publishes the libraries for all languages: on npm, Maven Central, PyPI and NuGet, and as a tag for Go. It runs all checks first.

## Release a version

1. Set the version, and merge that into `main`, for example as `chore: release 1.1.0`:

   ```sh
   node scripts/version.mjs 1.1.0
   ```

2. On GitHub, open "Actions", then "Mac", and see whether that has passed for the new commit on `main`. GitHub often has no free Mac, and then it fails after a quarter of an hour. In that case, choose "Re-run failed jobs" until it works. Nothing can be released without these tests.
3. Try the release. Open "Actions", then "Release", and choose "Run workflow". When the checks have passed, [approve it](#github). This makes all packages and publishes nothing. When it's done, its page has them for download.
4. Create a release on GitHub with the tag `v1.1.0` on `main`. As soon as you publish it, the workflow starts again. When the checks have passed, approve it once more, and it publishes the packages.

npm, PyPI and Go have the new version right away. NuGet needs some minutes, and Maven Central up to half an hour. If only some of the jobs fail, fix the reason and choose "Re-run failed jobs".

A published version can't be changed or replaced. If something is wrong with it, release another one.

Go takes a library from its repository, from the commit that has the tag `go/pdftemplate/v1.1.0`. The workflow adds this tag. Its commit isn't on `main`, because it also has the compiled engine. From version 2.0.0 on, Go wants the name of the library to end in `/v2`, so it has to change then, in `go/pdftemplate/go.mod` and wherever it's imported.

## Set it up once

### GitHub

Do this first, and before anybody else can write to the repository. Otherwise everybody who can write to it can also publish packages. If the workflow runs before the environment exists, GitHub makes one that protects nothing.

1. In the settings of the repository, open "Environments" and add one with the name `release`.
2. Turn on "Required reviewers" and add yourself. Leave "Prevent self-review" off as long as you are the only one, because you couldn't approve your own releases otherwise.
3. Under "Deployment branches and tags", choose "Selected branches and tags". Add the branch `main` and the tag `v*`. So a changed workflow on another branch can't publish anything.
4. Open "Rules", then "Rulesets", and add two rulesets for tags. In both, turn on "Restrict updates" and "Restrict deletions".
   - One for `v*`. Also turn on "Restrict creations" there, and add the role "Repository admin" to the bypass list.
   - One for `go/pdftemplate/v*`. Leave "Restrict creations" off, because the workflow has to add these tags.

Then each run of the workflow waits after its checks. Open its page, choose "Review deployments", select `release` and approve it. Before you do, make sure that it runs for the commit that you want to release.

One gap stays: everybody who can write to the repository can add a new tag for Go, and Go takes its versions from tags. So only give that permission to people you trust with it. Others can contribute from a fork.

### npm

npm can only trust a workflow with a package that already exists. So the first version is published by hand:

1. Create an account on [npmjs.com](https://www.npmjs.com) and turn on two-factor authentication.
2. Start the workflow as in step 3 above, download `npm` from its page and unpack it.
3. Publish it from your computer:

   ```sh
   npm login
   npm publish pdf-template-editor-1.0.0.tgz
   ```

When you release the next version, do this at most two days before, because npm forgets it if nothing is published in that time:

```sh
npm login
npx npm@11 trust github pdf-template-editor --file release.yml --repo charithdk/pdf-template-editor --env release --allow-publish
```

After that, it stays. The workflow needs no token.

### Maven Central

1. Sign in at [central.sonatype.com](https://central.sonatype.com) with the GitHub account `charithdk`. This account may then publish everything whose name starts with `io.github.charithdk`.
2. Open the page of your account there and choose "Generate User Token". It has two parts, a username and a password.
3. Make a key that signs the files, and publish its public part. Everybody can see the name and address in it.

   ```sh
   gpg --quick-generate-key "Your Name <you@example.com>" rsa4096 sign 5y
   gpg --list-keys "Your Name"    # shows its long number
   gpg --keyserver keyserver.ubuntu.com --send-keys <number>
   gpg --armor --export-secret-keys <number>
   ```

4. In the settings of the repository on GitHub, open "Environments", then `release`, and save these under "Environment secrets". Don't save them as secrets of the repository, because workflows on all branches could read them there.

   | Secret | What it is |
   |---|---|
   | `MAVEN_CENTRAL_USERNAME` | The first part of the token |
   | `MAVEN_CENTRAL_PASSWORD` | The second part of the token |
   | `GPG_PRIVATE_KEY` | Everything that the last command prints, with its first and last line |
   | `GPG_PASSPHRASE` | The passphrase that you chose for the key |

The next trial signs the files, which shows that the key works. The token is only used when a release is published.

### PyPI

1. Create an account on [pypi.org](https://pypi.org) and turn on two-factor authentication.
2. Open [the page for publishing](https://pypi.org/manage/account/publishing/) in the settings of your account. Add a pending publisher for GitHub with these values:

   | Field | Value |
   |---|---|
   | Project name | `pdf-template-engine` |
   | Owner | `charithdk` |
   | Repository name | `pdf-template-editor` |
   | Workflow name | `release.yml` |
   | Environment name | `release` |

The first release creates the project. Until then, somebody else could still take the name.

### NuGet

1. Sign in at [nuget.org](https://www.nuget.org) with a Microsoft account, and choose a user name.
2. In the menu of your account, open "Trusted Publishing". Add a policy with the repository owner `charithdk`, the repository `pdf-template-editor`, the workflow file `release.yml` and the environment `release`.
3. In the settings of the repository on GitHub, open "Secrets and variables", then "Actions" and "Variables". Add the variable `NUGET_USER` with your user name on nuget.org.

### After the first release

The main README and the page "Use elsewhere" of the demo say that nothing is published yet. Change that.
