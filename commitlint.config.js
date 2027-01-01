// The rules for commit messages and for the titles of pull requests: https://www.conventionalcommits.org
export default {
  extends: ['@commitlint/config-conventional'],
  rules: {
    // Only the first line has a limit. The text below it may have long lines, such as links.
    'body-max-line-length': [0],
    'footer-max-line-length': [0],
  },
}
