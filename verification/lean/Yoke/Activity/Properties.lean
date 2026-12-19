import Yoke.Activity.Model

namespace Yoke.Activity

-- FV-A01: even Starting is not an active activity display.
theorem inactive_unknown (s : RunState)
    (hr : s.process ≠ .running) (hs : s.process ≠ .stopping) :
    effectiveActivity s = .unknown := by
  simp [effectiveActivity, active, hr, hs]

-- FV-A02: an open approval takes priority over the stored activity.
theorem open_approval_priority (s : RunState) (hp : active s.process = true)
    (ha : ∃ a ∈ s.attentions, a.state = .open ∧ a.kind = .approval) :
    effectiveActivity s = .awaitingApproval := by
  have h : hasOpenApproval s.attentions = true := by
    simpa [hasOpenApproval, openApproval] using ha
  simp [effectiveActivity, hp, h]

theorem waiting_iff_open_request (s : RunState) :
    isWaitingForAnswer s = true ↔
      ∃ a ∈ s.attentions, a.state = .open ∧ (a.kind = .approval ∨ a.kind = .input) := by
  simp [isWaitingForAnswer, waitingKind]

-- FV-A03: strictly older, fully sequenced hooks preserve the entire state.
theorem stale_hook_unchanged (l : Language) (s : RunState) (last seq : Int)
    (prompt : Option String) (kind : Hook)
    (hl : s.lastHookSeq = some last) (hseq : seq < last) :
    reduce l s (.hook (some seq) prompt kind) = (s, { ignoredAsStale := true }) := by
  simp [reduce, reduceHook, isStale, hl, hseq]

def lifecycleView (s : RunState) :=
  (s.process, s.activity, s.attentions, s.pendingTools)

-- FV-A04: the sequence can advance; lifecycle fields cannot change after exit.
theorem terminal_hook_preserves (l : Language) (s : RunState)
    (seq : Option Int) (prompt : Option String) (kind : Hook)
    (hp : acceptsHooks s.process = false) :
    lifecycleView (reduce l s (.hook seq prompt kind)).1 = lifecycleView s := by
  simp only [reduce, reduceHook]
  split <;> simp_all [lifecycleView]

def runHooks (l : Language) (s : RunState) : List (Option Int × Option String × Hook) → RunState
  | [] => s
  | (seq, prompt, kind) :: rest => runHooks l (reduceHook l s seq prompt kind).1 rest

theorem terminal_hook_trace_preserves (l : Language) (s : RunState)
    (hooks : List (Option Int × Option String × Hook)) (hp : acceptsHooks s.process = false) :
    lifecycleView (runHooks l s hooks) = lifecycleView s := by
  induction hooks generalizing s with
  | nil => rfl
  | cons h rest ih =>
    obtain ⟨seq, prompt, kind⟩ := h
    have hv := terminal_hook_preserves l s seq prompt kind hp
    have hprocess : (reduceHook l s seq prompt kind).1.process = s.process :=
      congrArg (fun v => v.1) hv
    simpa only [runHooks] using (ih (reduceHook l s seq prompt kind).1
      (by simpa [hprocess] using hp)).trans hv

-- FV-A05: accepted Stop updates activity, preserving process lifetime.
theorem stop_is_response_finished (l : Language) (s : RunState)
    (seq : Option Int) (prompt : Option String)
    (hstale : isStale s.lastHookSeq seq = false) (hp : acceptsHooks s.process = true) :
    (reduce l s (.hook seq prompt .stop)).1.process = s.process ∧
    (reduce l s (.hook seq prompt .stop)).1.activity = .responseFinished := by
  simp [reduce, reduceHook, hstale, hp, applyHook, setActivity, closeWhere]

-- FV-A06: idle does not invent completion or an approval; it preserves attentions.
theorem idle_preserves_working (l : Language) (s : RunState)
    (seq : Option Int) (prompt : Option String)
    (hstale : isStale s.lastHookSeq seq = false) (hp : acceptsHooks s.process = true)
    (ha : s.activity = .working) :
    (reduce l s (.hook seq prompt .idlePrompt)).1.activity = .working ∧
    (reduce l s (.hook seq prompt .idlePrompt)).1.attentions = s.attentions ∧
    (reduce l s (.hook seq prompt .idlePrompt)).2.opened = [] := by
  simp [reduce, reduceHook, hstale, hp, applyHook, ha]

theorem idle_no_new_completion_or_approval (l : Language) (s : RunState)
    (seq : Option Int) (prompt : Option String)
    (hstale : isStale s.lastHookSeq seq = false) (hp : acceptsHooks s.process = true)
    (hf : s.activity ≠ .responseFinished) (ha : s.activity ≠ .awaitingApproval) :
    (reduce l s (.hook seq prompt .idlePrompt)).1.activity ≠ .responseFinished ∧
    (reduce l s (.hook seq prompt .idlePrompt)).1.activity ≠ .awaitingApproval ∧
    (reduce l s (.hook seq prompt .idlePrompt)).1.attentions = s.attentions := by
  by_cases hu : s.activity = .unknown
  · simp [reduce, reduceHook, hstale, hp, applyHook, hu, setActivity]
  · simp [reduce, reduceHook, hstale, hp, applyHook, hu, hf, ha]

theorem close_other_preserved (as : List Attention) (id : String) (a : Attention)
    (ha : a ∈ as) (hid : a.requestId ≠ id) :
    a ∈ closeAttentions as .resolved (fun b => decide (b.requestId = id)) := by
  apply List.mem_map.mpr
  exact ⟨a, ha, by simp [hid]⟩

theorem close_filter_other (as : List Attention) (id : String) :
    (closeAttentions as .resolved (fun a => decide (a.requestId = id))).filter
      (fun a => decide (a.requestId ≠ id)) = as.filter (fun a => decide (a.requestId ≠ id)) := by
  induction as with
  | nil => rfl
  | cons a rest ih =>
    by_cases hid : a.requestId = id <;> by_cases hopen : a.state = .open <;>
      simp_all [closeAttentions]

theorem permission_closed_process (l : Language) (s : RunState) (id : String) (o : Outcome) :
    (permissionClosed l s id o).1.process = s.process := by
  unfold permissionClosed
  split
  · dsimp only
    split <;> simp [closeWhere, setActivity]
  · rfl

-- FV-A07a: a close for a request that is not open is a complete no-op.
theorem close_missing_noop (l : Language) (s : RunState) (id : String) (o : Outcome)
    (h : ¬ ∃ a ∈ s.attentions, a.requestId = id ∧ a.state = .open) :
    reduce l s (.permissionClosed id o) = (s, {}) := by
  have hclosed : hasOpenRequest s.attentions id = false := by
    simpa [hasOpenRequest, Bool.eq_false_iff] using h
  simp [reduce, permissionClosed, hclosed]

-- FV-A07b: every different request record survives unchanged.
theorem close_unrelated_preserved (l : Language) (s : RunState) (id : String) (o : Outcome)
    (a : Attention) (ha : a ∈ s.attentions) (hid : a.requestId ≠ id) :
    a ∈ (reduce l s (.permissionClosed id o)).1.attentions := by
  have hkeep := close_other_preserved s.attentions id a ha hid
  simp only [reduce, permissionClosed]
  split
  · split <;> simpa [closeWhere, setActivity] using hkeep
  · exact ha

-- Preserve order and multiplicity too, even with repeated request IDs.
theorem close_unrelated_records_equal (l : Language) (s : RunState) (id : String) (o : Outcome) :
    (reduce l s (.permissionClosed id o)).1.attentions.filter
      (fun a => decide (a.requestId ≠ id)) = s.attentions.filter (fun a => decide (a.requestId ≠ id)) := by
  have hkeep := close_filter_other s.attentions id
  simp only [reduce, permissionClosed]
  split
  · split <;> simpa [closeWhere, setActivity] using hkeep
  · rfl

theorem set_activity_closed (s : RunState) (fx : Effects) (a : Activity) (reason : String) :
    (setActivity s fx a reason).2.closed = fx.closed := by
  unfold setActivity
  split <;> rfl

theorem close_effects_target_only (l : Language) (s : RunState) (id : String) (o : Outcome) :
    ∀ entry ∈ (reduce l s (.permissionClosed id o)).2.closed, entry.1 = id := by
  have hclosed : ∀ entry ∈ (closeWhere s {} .resolved (fun a => decide (a.requestId = id))).2.closed,
      entry.1 = id := by
    intro entry hentry
    simp only [closeWhere, List.nil_append, List.mem_map] at hentry
    obtain ⟨a, ha, rfl⟩ := hentry
    have hpred := (List.mem_filter.mp ha).2
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hpred
    exact hpred.2
  simp only [reduce, permissionClosed]
  split
  · split <;> simpa only [set_activity_closed] using hclosed
  · simp

-- FV-A07c: closing one request cannot hide another open approval.
theorem close_remaining_approval (l : Language) (s : RunState) (id : String) (o : Outcome)
    (hp : active s.process = true)
    (ha : ∃ a ∈ s.attentions, a.requestId ≠ id ∧ a.state = .open ∧ a.kind = .approval) :
    effectiveActivity (reduce l s (.permissionClosed id o)).1 = .awaitingApproval := by
  obtain ⟨a, hmem, hid, hopen, hkind⟩ := ha
  apply open_approval_priority
  · simpa only [reduce, permission_closed_process] using hp
  · exact ⟨a, close_unrelated_preserved l s id o a hmem hid, hopen, hkind⟩

end Yoke.Activity
