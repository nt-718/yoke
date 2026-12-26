# Decision records (ADRs)

Reader: someone who later asks why things are this way and whether they can change them.

If the repository has an ADR template or a dedicated skill, follow it. Otherwise, use this format.

Template: [templates/decision-record.md](../templates/decision-record.md)

- Record one decision at a time.
- Include the drawbacks of the option you chose.
- List only options you really considered. Don't invent some afterward for comparison.
- Don't rewrite the decision in an accepted record. To change it, write a new record and link the two.
- Under `Verification`, keep at least one of `Verified` and `Not verified`.
- Under `Revisit When`, give a condition you can recognize, such as "more than 10,000 entries a day" rather than "when usage grows".

## Example

Giving the reason:

- Poor: Use SQLite, because it's simple and works well.
- Good: Use SQLite, because only one app on one Mac writes to it, and users don't have to install a server.

## Check

- Does the title alone say what was decided?
- Does the reason explain how the choice differs from the other options?
- If it changes an earlier decision, can readers get from either record to the other?
