# Review comments and replies

Reader: the author of the pull request. From the comment alone, they should know whether to change something and what to do.

## Labels

| Label | Meaning | What the author does |
| --- | --- | --- |
| `must` | A bug, security hole, data loss, and so on | Fix before merging |
| `should` | Works now but will cause trouble later | Fix it, or reply with why not |
| `ask` | The intent or assumption isn't clear | Answer |
| `nits` | Taste or formatting | Optional |
| `good` | A choice worth keeping | Nothing |

Choose the label by the effect, not by how sure you are. If you lack evidence, use `ask`.

## Comments on a line

For a problem, use [review-comment.md](../templates/review-comment.md). For a question, use [review-question.md](../templates/review-question.md).

- Make one point per comment. If the same problem appears in several places, comment on one and list the others.
- Cover only what the pull request changes and what those changes break. For an older problem, suggest a separate issue instead.
- Before writing, look at the callers and existing tests to confirm that the problem really happens.
- Write about the code, not the author. Ask "What happens if X is empty?" rather than "Why did you do this?"
- Use a ` ```suggestion ` block only if it works as an exact replacement for the selected lines.
- Keep `nits` few. Leave out anything a formatter or linter would catch.
- One or two sentences are enough for a small point.

Example (problem):

> **must**: `update` changes the record without checking permission.
>
> A signed-in user can overwrite someone else's record by changing the ID in the URL. `show` calls `authorize`, but `update` doesn't.
>
> Calling `authorize('update', record)` before the update should fix it.

Example (question):

> **ask**: Is the limit of three retries there to match the API's limit?
>
> The caller, `sync`, also retries up to three times, so repeated failures can lead to nine calls.
>
> If it is, I'd retry in only one of the two places.

Example (taste):

> **nits**: `invoices` instead of `data` would make the totals below easier to read.

Example (good choice):

> **good**: Separating the deadline check from reading the clock lets the tests run without faking time.

## Summary

Template: [templates/review-summary.md](../templates/review-summary.md)

Don't repeat the line comments. If you found nothing, give only the conclusion and what you reviewed.

Approving or requesting changes is the user's decision, so post as a plain comment unless told otherwise.

## Replies

Say in the first sentence what you did about the comment.

Template: [templates/review-reply.md](../templates/review-reply.md) (use only the part that applies)

| Response | What to write |
| --- | --- |
| Fixed | What you changed, and the commit ID |
| Fixed differently | The approach you chose, and why it differs from the suggestion |
| Won't fix | The reason and evidence. If you'll handle it later, the issue number |
| Not applicable | Evidence that the reported state can't happen |
| Answer | The answer, with the file and line that support it |
| Unresolved | What you checked and what is still unclear |

- Confirm in the code that the comment is right before replying. If it's wrong, use `Not applicable`.
- Say it's fixed only after you push.
- Don't open with a sentence that only thanks or apologizes.
- Leave resolving the thread to the reviewer unless the repository or the user says otherwise.

Example (fixed):

> Fixed in `abc1234`. `destroy` had the same gap, so both now check permission. I added a test that gets a 403 for someone else's record.

Example (won't fix):

> I'm leaving this as it is in this PR. The list holds at most 50 items, and I couldn't measure any delay from the current sort. I'll revisit it in #120, which removes that limit.

Example (not applicable):

> `user` can't be null here. `requireLogin` redirects to the sign-in page first (`routes.ts:42`). I also confirmed with a signed-out test that this code isn't reached.

## Check

- Line comment: can the author decide whether to change it and what to do next? Did you say when the problem happens?
- Summary: do the counts match the comments? Did you say what you didn't review?
- Reply: does the first sentence answer the comment? Is the commit you mention pushed?
