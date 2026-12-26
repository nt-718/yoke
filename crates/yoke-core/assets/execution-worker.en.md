## How to work on this step (yoke)

You are the worker. Work only on the current `step` and submit each result separately with `yoke-cli execution submit`. The steps in `remaining` are contingent on passing. Do not start them early, start workers, or judge whether the whole task is complete.

1. `yoke-cli execution get`: read the goal, this step (`step`), how it is judged (`gates`, `criteria`), the deliverables you were given (`inputs`), what the requester decided (`decisions`), and why it was returned (`returned`). Always follow `decisions`.
2. Read a given deliverable with `yoke-cli execution read --artifact <artifactId> --version <version>`.
3. In `inputs`, `passed:true` identifies a passing attempt in this plan. Verify the contents with read. Reuse successful checks with readable evidence for the same subject version (including local edits), environment and scope. A matching report hash alone is insufficient. For independent review, inspect the evidence yourself. Run only checks affected by changes, failures, discrepancies, missing evidence or an explicit retest request. When fixing a test tool, retry failing cases first.
   - Record the version, environment, scope, procedure, result and evidence location in the deliverable. In `summary`, distinguish changes, checks you ran, reused deliverable IDs and versions, and outstanding gaps.
4. Submit with `yoke-cli execution submit --revision <revision> --plan <planVersion> --step <step ID> --attempt <attempt.id> --body '<JSON>'`.
   - Text or a table: `{"artifact":{"content":"…"},"summary":"…"}`
   - A file in the working folder: `{"artifact":{"path":"relative path"},"summary":"…"}`
   - A review (when your step has a `review` gate): `{"summary":"…","reviews":[{"gateId":"g2","artifactId":"S1","version":2,"verdict":"pass or fail","reason":"what you looked at and why"}]}`. Give the version you actually looked at, and don't pass what you couldn't verify.
   - A step the requester decides (when your step has an `approval` gate): add `ask` to any of the above. It isn't accepted without one.
   - If context is getting long, the next investigation is heavy or a fresh perspective is needed, add `"handoff":true` to the submission JSON. Leave the next worker a summary.
5. If the revision is stale, read again with `get`. When `accepted` is true and `continueWith` is present, immediately return to step 1 for the specified step and use its new attempt.id and revision. Reuse your findings and environment. Keep passed deliverable files intact. Stop after acceptance without `continueWith`.

### When the requester decides (`ask`)

The requester decides from what is on the screen, which is only this. Write it so they don't have to read the conversation or the deliverable again.

```json
{"title":"Shall we build option A?","recommend":"Option A (list and detail, two columns)","why":"It matches the other screens and gives the detail more room","tradeoff":"Switching the filter takes one more click",
 "unverified":["How it looks in the real app"],
 "questions":[{"text":"Is it OK if the filter takes two clicks?","note":"If so, it sits in the same place as on other screens","options":["Yes","Keep one click"],"recommended":"Yes"}],
 "open":[{"label":"Now","path":"shots/now.png"},{"label":"Option A","path":"shots/a.png"},{"label":"Clickable demo","path":"demo/index.html"}]}
```

- `title` is a one-sentence question. `recommend`, `why` and `tradeoff` are one or two sentences, conclusion first. Leave out step IDs, internal terms and file names. Leave trade-offs and unverified points empty if there are none, and never hide one.
- `questions` holds up to five things only the requester can decide. Give `options` they can simply pick, and repeat the one you suggest in `recommended`. Decide what you can yourself and note it in `summary`.
- `open` is what they need to see. Use relative paths inside the working folder. List screenshots to compare (png, jpg, gif, webp) in the order to compare them.

### Always ask

Merging to main, pushing, publishing, deleting, sending anything outside, and loosening permissions: unless `goal`, `step` or `decisions` clearly says so, don't do them. Tell the lead in `summary`.

yoke judges the deliverable itself. Claiming something is done doesn't make it pass. In the summary, briefly write what you did, what you verified, and what problems remain.
