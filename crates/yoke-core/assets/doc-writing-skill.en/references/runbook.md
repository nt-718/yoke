# Runbooks

Reader: someone who doesn't do this often and may be in a hurry. They should be able to finish by following the steps in order.

Template: [templates/runbook.md](../templates/runbook.md)

## Writing

- Put one action in each step, with what they see when it works. If there is nothing to see, leave out `Expected`.
- Warn about actions that can't be undone or that stop something **before** the step.
- Write commands that can be run as they are. Mark values to replace as `<name>`, and say where to find them.
- If the next step depends on the result, say where to go, such as "If you see X, go to step 5".
- Under `Verify`, say how to confirm that the goal was met, not that each step worked.
- If it can't be undone, say so under `Rollback` and give the next best option.
- Run it from start to finish and update `Last verified`. Give the numbers of any steps you didn't try.

## Example

Poor:

> 1. Back up the database and run the migration properly.

Good:

> 1. Quit the app. If it's running, the backup may be incomplete.
> 2. Back up the database.
>
>    ```bash
>    sqlite3 app.db ".backup 'app-before.db'"
>    ```
>
>    Expected: `app-before.db` is created

## Check

- Can someone finish it without asking you?
- If a step fails, can they tell whether to continue or go back?
- Is there a warning before every action that can't be undone?
