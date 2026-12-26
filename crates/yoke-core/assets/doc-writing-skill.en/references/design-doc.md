# Design docs

Readers: people who comment on the design, decide on it, and build it.

Template: [templates/design-doc.md](../templates/design-doc.md)

To record a single choice and its reason, write a decision record instead.

## Writing

- Say in the first paragraph how you'll solve it and what you need readers to decide.
- Separate what exists now from what you plan to build.
- State `Goals` so that you can tell whether they were met, and say under `Testing` how you'll check each one.
- For a flow with three or more parts, use a diagram or numbered steps.
- For `Failure Handling`, consider failed communication, stopping partway, running twice, and mixing with old data. Include only what applies.
- Keep the optional sections if the design involves permissions, outside communication, personal data, or existing data.
- Don't copy lists that the code already shows. Link to the source file.
- After building it, update `Status` and note what changed from the design.

## Example

Writing `Goals`:

- Poor: Make notifications fast and easy to use
- Good: A notification reaches registered devices within 30 seconds of a session starting to wait for an answer

## Check

- Does the first paragraph give the approach and what needs deciding?
- Does every goal have a way to check it?
- Are the reasons for rejecting options tied to the goals or constraints?
- Is anything undecided written as if it were settled?
