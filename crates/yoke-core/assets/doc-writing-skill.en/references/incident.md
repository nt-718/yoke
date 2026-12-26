# Incident updates and postmortems

Add a time zone to every time. Separate confirmed facts from guesses.

## Updates

Readers: people affected and people waiting for a fix.

Template: [templates/incident-update.md](../templates/incident-update.md)

| Status | When to use it |
| --- | --- |
| Investigating | You know the impact but not the cause |
| Identified | You confirmed the cause and are fixing it |
| Monitoring | The fix is in, and you're watching whether it worked |
| Resolved | You confirmed the recovery |

- Start with the impact. The name of an internal component doesn't tell readers whether it affects them.
- Give an expected recovery time only if you have grounds for it.
- Post at the time you promised, even if nothing has changed.

Example:

> **Identified** (2026-12-26 14:20 JST): Some users can't save files. Viewing files still works.
>
> - Known: Storage has reached its limit
> - Action: Adding storage
> - Workaround: Keep the editing window open and copy your work somewhere safe
> - Next update: 14:50

## Postmortems

Readers: people who will prevent it from happening again, and people who face something similar later.

Template: [templates/postmortem.md](../templates/postmortem.md)

- Write about where the system failed to prevent it, not who made a mistake. Don't stop at "not checked carefully enough"; say why it could go ahead without a check.
- Put only times you confirmed from records in `Timeline`. If it started and was noticed at different times, include both.
- Write `Action Items` so that you can tell when they're done. "Be careful" or "Tell everyone" isn't enough.
- If the owner or due date isn't settled, write "Not decided". Don't fill it in yourself.

Writing an `Action`:

- Poor: Watch the storage
- Good: Alert the person on call when storage passes 80%

## Check

- Update: can readers tell whether they're affected and what they can do now? Is there a time for the next update?
- Postmortem: do the action items address the cause? Is any guess written as fact?
