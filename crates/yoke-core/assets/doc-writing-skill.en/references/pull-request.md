# Pull request title and description

Readers: reviewers about to open the diff, and people who look up the history later.

## Material

Read the whole diff against the base (`git diff <base>...HEAD`) and the list of commits. Don't write from the last commit alone.

## Title

Say in one line what changes once it's merged. Avoid titles that hide the content, such as "Fix settings" or "Update files". Add a prefix (`feat:` and so on) or an ID only if the repository uses them.

## Format

If the repository has a pull request template, use its headings and fit the content below into them.

Template: [templates/pull-request.md](../templates/pull-request.md)

## Writing

- Don't list changes file by file; the diff shows that. Only for a large pull request with several parts, add a table that shows the order to review them in.
- If most of the diff is renames or generated files, say so and point to what needs review.
- Under `Automated`, give the commands and results. Under `Manual`, give what a person did, or what was done on a real device, and what they saw. Say so when a check used mocks or fixtures. If a check failed, say so and why.
- If the interface changed, attach before and after images. If you can't, remove `Screenshots` and describe the difference under `Changes`.
- Use `Closes` only for issues this pull request completes. For partial work, write `Related to #number`.
- For a small pull request, one or two sentences each under `Changes` and `Verification` are enough.
- When you add commits, update the description to match the current diff.

## Example

Poor:

> Improved notifications. Changed `notify.ts` and `Settings.tsx` and added tests.

Good:

> ## Changes
>
> When saving failed, nothing appeared, so it looked as if the settings were saved. A message now shows the reason.
>
> ## Verification
>
> - Automated: `npm run test:web` passes
> - Manual: chose a folder that can't be written to and saw the message
> - Not verified: a full disk

## Check

- Do the title and first paragraph alone tell readers what changes after merging?
- Does `Before merging` cover compatibility, migration, and anything hard to undo?
- Did you run the checks you list against the current diff?
- Is there a large change in the diff that you didn't mention?
