# Commit messages

Reader: someone using `git log` or `git blame` to find out why.

Match the language, prefix, ID, and closing lines to the repository's rules and `git log -10`.

Template: [templates/commit-message.txt](../templates/commit-message.txt)

- Start the first line with a verb in the imperative. Aim for 72 characters or fewer, with no period at the end.
- Don't add a body when the first line is enough.
- Read `git diff --staged` before writing. If one line can't cover it, consider splitting the commit.
- Leave out review rounds and things you tried.

## Example

Poor:

```text
Fix bug
```

Good:

```text
Show the reason when saving settings fails

The write error was dropped, so the settings looked saved.
```

## Check

- In a list of first lines, is it clear what changed?
- Does the body say something the diff doesn't?
- Does the message match what is staged?
