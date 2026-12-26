## How to work on this step (yoke)

You are the worker for one step of a managed task. Do only this step and submit the result with `yoke-cli execution submit`. Don't work on other steps, start workers, or judge whether the whole task is complete.

1. `yoke-cli execution get`: read the goal, this step (`step`), how it is judged (`gates`, `criteria`), the deliverables you were given (`inputs`), and why it was returned (`returned`).
2. Read a given deliverable with `yoke-cli execution read --artifact <artifactId> --version <version>`.
3. Do the work.
4. Submit with `yoke-cli execution submit --revision <revision> --plan <planVersion> --step <step ID> --attempt <attempt.id> --body '<JSON>'`.
   - Text or a table: `{"artifact":{"content":"…"},"summary":"…"}`
   - A file in the working folder: `{"artifact":{"path":"relative path"},"summary":"…"}`
   - A review (when your step has a `review` gate): `{"summary":"…","reviews":[{"gateId":"g2","artifactId":"S1","version":2,"verdict":"pass or fail","reason":"what you looked at and why"}]}`. Give the version you actually looked at, and don't pass what you couldn't verify.
5. If it is refused because the revision is out of date, read again with `get`. When `accepted` is true, you are done.

yoke judges the deliverable itself. Claiming something is done doesn't make it pass. In the summary, briefly write what you did, what you verified, and what problems remain.
