# Issues

Reader: whoever picks it up later. They should be able to start without asking you.

Look for an existing issue first. If the repository has an issue template, use it. Don't describe a security hole in a public issue; point to the contact in `SECURITY.md`.

In the title, say what goes wrong for a bug, or what will be true when a task is done.

## Bug

Template: [templates/issue-bug.md](../templates/issue-bug.md)

## Improvement or task

Template: [templates/issue-task.md](../templates/issue-task.md)

## Writing

- Cover one problem per issue. Split parts that can be finished separately.
- If you couldn't reproduce it, say so.
- If the solution isn't settled, write it as a proposal and keep it out of `Acceptance Criteria`.
- Under `Findings` in a bug, separate what you confirmed from what you suspect. If you don't know the cause, remove the section.
- Include only the relevant part of a log. Remove credentials, personal paths, and real conversations.

## Examples

Bug title:

- Poor: `Save bug`
- Good: `Settings look saved when the folder can't be written to`

Task title:

- Poor: `Refactor the settings page`
- Good: `Save settings in one place so every page reports failures`

Acceptance criteria:

- Poor: `Errors are handled properly`
- Good: `Saving to a folder that can't be written to shows the reason in a message`

## Check

- Can someone reproduce it or start work without asking you?
- Can each criterion be answered with yes or no?
- Is there already an issue for this?
