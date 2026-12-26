---
name: doc-writing
description: Write or revise development documents that people read, using a set format for each kind. Covers GitHub pull request titles and descriptions, review comments and replies, issues, commit messages, decision records (ADRs), READMEs, runbooks, design docs, incident reports, and progress updates. Use when asked to "open a PR", "write the description", "write a review comment", "reply to the review", "file an issue", "write an ADR", "write a README", "document this", or "edit this text", and whenever one of these comes up during other work.
---

# Write development documents

## Steps

1. Pick the kind from the table below, and read only its guide.
2. Check the repository's rules: templates (`.github/`, `docs/adr/TEMPLATE.md`, and so on), `CLAUDE.md`, `CONTRIBUTING.md`, and any dedicated skills. **Where they differ from this format, follow the repository.**
3. Check your material at the source. Read the diff, commits, issues, and test output; don't write from memory of the conversation.
4. Copy the template from `templates/` and fill in each `<…>`. Don't change the original.
   - No mark: always write it. If you don't know, write "Unknown" or "Not decided".
   - `<!-- Optional -->`: keep it only when there is something to say. `<!-- Optional: … -->` tells you when to use it.
   - `<!-- Can omit: … -->`: you may leave it out in that case. Otherwise, always write it.
   - Remove every note (`<!-- … -->`) before handing the document over.
5. Go through the "Check" list in the guide, then "Before handing over" below.
6. Show, save, or post it, whichever was asked. "Write" means a draft. Open a pull request or post a comment only when asked to.

| Document | Guide | Template |
| --- | --- | --- |
| Pull request title and description | [pull-request](references/pull-request.md) | [pull-request.md](templates/pull-request.md) |
| Review comment on a line | [review-comment](references/review-comment.md) | [review-comment.md](templates/review-comment.md) |
| Review question on a line | [review-comment](references/review-comment.md) | [review-question.md](templates/review-question.md) |
| Review summary | [review-comment](references/review-comment.md) | [review-summary.md](templates/review-summary.md) |
| Reply to a review comment | [review-comment](references/review-comment.md) | [review-reply.md](templates/review-reply.md) |
| Issue (bug) | [issue](references/issue.md) | [issue-bug.md](templates/issue-bug.md) |
| Issue (improvement or task) | [issue](references/issue.md) | [issue-task.md](templates/issue-task.md) |
| Commit message | [commit-message](references/commit-message.md) | [commit-message.txt](templates/commit-message.txt) |
| Decision record (ADR) | [decision-record](references/decision-record.md) | [decision-record.md](templates/decision-record.md) |
| README | [readme](references/readme.md) | [readme.md](templates/readme.md) |
| Runbook | [runbook](references/runbook.md) | [runbook.md](templates/runbook.md) |
| Design doc | [design-doc](references/design-doc.md) | [design-doc.md](templates/design-doc.md) |
| Incident update | [incident](references/incident.md) | [incident-update.md](templates/incident-update.md) |
| Postmortem | [incident](references/incident.md) | [postmortem.md](templates/postmortem.md) |
| Progress update | [progress](references/progress.md) | [progress.md](templates/progress.md) |

For any other kind, follow the shared rules only.

## Shared rules

**Start from the reader.** Decide who will read it and what they will do next. Explain or leave out history they don't know and names you made up while working.

**Lead with the conclusion.** The first one or two sentences should say what happened or what you need. Don't write in the order you did the work.

**Be specific.** Say what changed and how, not "improved" or "handled properly". Copy interface text, commands, numbers, and file names exactly.

**Separate facts from guesses.** Say how you confirmed what you confirmed, and mark the rest with `Not verified:`. Never report a check you didn't run as passing.

**Match the length to the content.** Remove optional sections that have nothing to say; don't fill them with "None" or "N/A". For a small change or a short message, one sentence per required section is enough. Keep the sections of a repository's own template.

**Choose the right form.** Use bullets for parallel items, numbers for ordered steps, a table to compare several things on the same points, and prose for reasons and causes.

**Use one language.** Take the first that applies: what the user asked for, the repository's rules, the language of the comment you're replying to, or the language of the conversation. Keep commands, code, interface text, and errors as they are.

**Check who can see it.** Leave out credentials, personal paths, real conversations, and the names of private repositories or customers. Take extra care in public repositories.

## Before handing over

- Are there unfilled blanks or empty sections? For a draft saved to a file, run this command, where `<skill folder>` is the folder containing this SKILL.md. If `python3` isn't available, check by eye.

  ```bash
  python3 <skill folder>/scripts/check_draft.py <draft.md>
  ```

- Can someone who hasn't seen the diff or the conversation get the point from the first paragraph?
- Did you confirm every fact at its source?
- Does it say anything twice?
- Do the links, file paths, and issue numbers exist?
