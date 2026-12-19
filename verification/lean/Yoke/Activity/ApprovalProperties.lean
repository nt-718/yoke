import Yoke.Activity.Properties

namespace Yoke.Activity

-- Connect the hook rules below to the sequence/process guards in the reducer.
theorem accepted_hook (l : Language) (s : RunState) (seq : Option Int)
    (prompt : Option String) (kind : Hook)
    (hs : isStale s.lastHookSeq seq = false) (hp : acceptsHooks s.process = true) :
    reduce l s (.hook seq prompt kind) =
      applyHook l { s with lastHookSeq := seq.or s.lastHookSeq } prompt kind := by
  simp [reduce, reduceHook, hs, hp]

-- FV-A08: a binding needs BOTH fields, and the most recent match wins.
theorem matching_tool_matches (tools : List PendingTool) (name digest : String) (p : PendingTool)
    (h : matchingTool tools name digest = some p) :
    p.toolName = name ∧ p.inputDigest = digest := by
  have hm := List.find?_some h
  simpa [toolMatches] using hm

theorem latest_matching_tool (before after : List PendingTool) (p : PendingTool) (name digest : String)
    (hm : p.toolName = name ∧ p.inputDigest = digest)
    (ha : ∀ q ∈ after, ¬ (q.toolName = name ∧ q.inputDigest = digest)) :
    matchingTool (before ++ p :: after) name digest = some p := by
  have hn : after.reverse.find? (fun q => toolMatches q name digest) = none := by
    simpa [toolMatches] using ha
  simp only [matchingTool, List.reverse_append, List.reverse_cons, List.find?_append, hn]
  simp [toolMatches, hm]

theorem unmatched_permission_id (s : RunState) (name digest : String)
    (h : matchingTool s.pendingTools name digest = none) :
    permissionId s name digest = s!"perm:{s.currentTurn.getD "-"}:{digest}" := by
  simp [permissionId, h]

theorem linked_permission_id (s : RunState) (name digest : String) (p : PendingTool)
    (h : matchingTool s.pendingTools name digest = some p) :
    permissionId s name digest = s!"tool:{p.toolUseId}" := by
  simp [permissionId, h]

theorem drop_first_closed_preserves_open (xs : List Attention) (a : Attention)
    (ha : a ∈ xs) (ho : a.state = .open) : a ∈ dropFirstClosed xs := by
  induction xs with
  | nil => simp at ha
  | cons b rest ih =>
    by_cases hab : a = b
    · subst b; simp [dropFirstClosed, ho]
    · have hm : a ∈ rest := (List.mem_cons.mp ha).resolve_left hab
      by_cases hb : b.state = .open
      · simpa [dropFirstClosed, hb] using List.mem_cons_of_mem b (ih hm)
      · simpa [dropFirstClosed, hb] using hm

theorem open_attention_fresh (s : RunState) (fx : Effects) (a : Attention)
    (hf : hasOpenRequest s.attentions a.requestId = false) (ho : a.state = .open) :
    a ∈ (openAttention s fx a).1.attentions := by
  simp only [hasOpenRequest] at hf
  simp only [openAttention, hf, Bool.false_eq_true, ↓reduceIte]
  split
  · apply drop_first_closed_preserves_open
    · simp
    · exact ho
  · simp

theorem open_attention_process (s : RunState) (fx : Effects) (a : Attention) :
    (openAttention s fx a).1.process = s.process := by
  unfold openAttention
  split <;> rfl

theorem open_attention_preserves_open (s : RunState) (fx : Effects) (added a : Attention)
    (ha : a ∈ s.attentions) (ho : a.state = .open) :
    a ∈ (openAttention s fx added).1.attentions := by
  unfold openAttention
  split
  · exact ha
  · rename_i hno
    have hid : a.requestId ≠ added.requestId := by
      intro heq
      apply hno
      exact List.any_eq_true.mpr ⟨a, ha, by simp [heq, ho]⟩
    have hm : a ∈ s.attentions.filter (fun b => decide (b.requestId ≠ added.requestId)) ++ [added] := by
      exact List.mem_append.mpr (.inl (List.mem_filter.mpr ⟨ha, by simp [hid]⟩))
    dsimp only
    split
    · exact drop_first_closed_preserves_open _ a hm ho
    · exact hm

theorem request_permission_marks_waiting (l : Language) (s : RunState) (prompt : Option String)
    (name digest summary : String) :
    (applyHook l s prompt (.permissionRequest name digest summary)).1.activity = .awaitingApproval ∧
    (applyHook l s prompt (.permissionRequest name digest summary)).1.permissionRequestSeen = true ∧
    (applyHook l s prompt (.permissionRequest name digest summary)).2.permissionRequestId =
      some (permissionId s name digest) := by
  simp only [applyHook, requestPermission, openAttention]
  split <;> simp [setActivity]
  all_goals split <;> rfl

theorem fresh_permission_opens (l : Language) (s : RunState) (name digest summary : String)
    (hf : hasOpenRequest s.attentions (permissionId s name digest) = false) :
    permissionAttention s name digest summary ∈ (requestPermission l s name digest summary).1.attentions := by
  have h := open_attention_fresh { s with permissionRequestSeen := true }
    { permissionRequestId := some (permissionId s name digest) }
    (permissionAttention s name digest summary) hf rfl
  simpa [requestPermission, setActivity] using h

theorem request_permission_process (l : Language) (s : RunState) (name digest summary : String) :
    (requestPermission l s name digest summary).1.process = s.process := by
  simpa [requestPermission, setActivity] using open_attention_process
    { s with permissionRequestSeen := true } { permissionRequestId := some (permissionId s name digest) }
    (permissionAttention s name digest summary)

theorem fresh_permission_waiting (l : Language) (s : RunState) (name digest summary : String)
    (hf : hasOpenRequest s.attentions (permissionId s name digest) = false)
    (hp : active s.process = true) :
    isWaitingForAnswer (requestPermission l s name digest summary).1 = true ∧
    effectiveActivity (requestPermission l s name digest summary).1 = .awaitingApproval := by
  have hm := fresh_permission_opens l s name digest summary hf
  constructor
  · apply (waiting_iff_open_request _).mpr
    exact ⟨permissionAttention s name digest summary, hm, rfl, .inl rfl⟩
  · apply open_approval_priority
    · simpa only [request_permission_process] using hp
    · exact ⟨permissionAttention s name digest summary, hm, rfl, rfl⟩

theorem close_keeps_member (as : List Attention) (a : Attention) (to : AttentionState)
    (pred : Attention → Bool) (ha : a ∈ as) (hp : pred a = false) :
    a ∈ closeAttentions as to pred := by
  exact List.mem_map.mpr ⟨a, ha, by simp [hp]⟩

theorem close_keeps_nonopen (as : List Attention) (a : Attention) (to : AttentionState)
    (pred : Attention → Bool) (ha : a ∈ as) (ho : a.state ≠ .open) :
    a ∈ closeAttentions as to pred := by
  exact List.mem_map.mpr ⟨a, ha, by simp [ho]⟩

theorem close_resolves_member (as : List Attention) (a : Attention) (to : AttentionState)
    (pred : Attention → Bool) (ha : a ∈ as) (ho : a.state = .open) (hp : pred a = true) :
    { a with state := to } ∈ closeAttentions as to pred := by
  exact List.mem_map.mpr ⟨a, ha, by simp [ho, hp]⟩

-- FV-A09: starting another tool never closes an approval; only input waits are closed.
theorem pre_tool_preserves_approval (l : Language) (s : RunState) (id : Option String)
    (name digest : String) (a : Attention) (ha : a ∈ s.attentions) (hk : a.kind = .approval) :
    a ∈ (preTool l s id name digest).1.attentions := by
  have hm := close_keeps_member s.attentions a .resolved
    (fun a => decide (a.kind = .input)) ha (by simp [hk])
  by_cases hc : hasOpenApproval
      (closeAttentions s.attentions .resolved (fun a => decide (a.kind = .input))) = true
  all_goals simpa [preTool, closeWhere, setActivity, hc] using hm

theorem pre_tool_resolves_input (l : Language) (s : RunState) (id : Option String)
    (name digest : String) (a : Attention) (ha : a ∈ s.attentions)
    (ho : a.state = .open) (hk : a.kind = .input) :
    { a with state := AttentionState.resolved } ∈ (preTool l s id name digest).1.attentions := by
  have hm := close_resolves_member s.attentions a .resolved
    (fun a => decide (a.kind = .input)) ha ho (by simp [hk])
  by_cases hc : hasOpenApproval
      (closeAttentions s.attentions .resolved (fun a => decide (a.kind = .input))) = true
  all_goals simpa [preTool, closeWhere, setActivity, hc] using hm

theorem pre_tool_pending (l : Language) (s : RunState) (id : Option String) (name digest : String) :
    (preTool l s id name digest).1.pendingTools = match id with
      | none => s.pendingTools
      | some id =>
        let tools := s.pendingTools ++ [{ toolUseId := id, toolName := name, inputDigest := digest }]
        if tools.length > 32 then tools.tail else tools := by
  by_cases hc : hasOpenApproval
      (closeAttentions s.attentions .resolved (fun a => decide (a.kind = .input))) = true
  all_goals simp [preTool, closeWhere, setActivity, hc] <;> rfl

theorem pre_tool_pending_bound (l : Language) (s : RunState) (id : Option String) (name digest : String)
    (h : s.pendingTools.length ≤ 32) : (preTool l s id name digest).1.pendingTools.length ≤ 32 := by
  rw [pre_tool_pending]
  cases id with
  | none => exact h
  | some id =>
    dsimp only
    split <;> simp_all only [List.length_tail, List.length_append, List.length_singleton] <;> omega

def completionProtected (id : Option String) (a : Attention) : Bool :=
  decide (a.weak = false) && !completionTarget id a

theorem close_filter_protected (as : List Attention) (to : AttentionState)
    (pred keepRecord : Attention → Bool)
    (keep : ∀ a, keepRecord a = true → pred a = false)
    (stable : ∀ a, keepRecord { a with state := to } = keepRecord a) :
    (closeAttentions as to pred).filter keepRecord = as.filter keepRecord := by
  induction as with
  | nil => rfl
  | cons a rest ih =>
    by_cases hc : a.state = .open ∧ pred a = true
    · have hn : keepRecord a = false := by
        apply Bool.eq_false_iff.mpr
        intro hp
        have := keep a hp
        simp_all
      simp only [closeAttentions] at ih
      simp [closeAttentions, hc, stable, hn, ih]
    · simp only [closeAttentions] at ih
      simp [closeAttentions, hc, List.filter_cons, ih]

-- FV-A10: tool completion preserves strong approvals for every different tool ID.
theorem finish_tool_preserves_strong_other (l : Language) (s : RunState) (id : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (hw : a.weak = false)
    (hi : completionTarget id a = false) :
    a ∈ (finishTool l s id).1.attentions := by
  have hfirst := close_keeps_member s.attentions a .resolved (completionTarget id) ha hi
  have hsecond := close_keeps_member _ a .resolved (weakCurrent s.currentTurn) hfirst
    (by simp [weakCurrent, hw])
  simp only [finishTool]
  split <;> simpa [closeWhere, setActivity] using hsecond

theorem finish_tool_process (l : Language) (s : RunState) (id : Option String) :
    (finishTool l s id).1.process = s.process := by
  simp only [finishTool]
  split <;> rfl

theorem finish_tool_keeps_approval_priority (l : Language) (s : RunState) (id : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (hw : a.weak = false)
    (hi : completionTarget id a = false) (ho : a.state = .open) (hk : a.kind = .approval)
    (hp : active s.process = true) :
    effectiveActivity (finishTool l s id).1 = .awaitingApproval := by
  apply open_approval_priority
  · simpa only [finish_tool_process] using hp
  · exact ⟨a, finish_tool_preserves_strong_other l s id a ha hw hi, ho, hk⟩

theorem finish_tool_strong_other_records (l : Language) (s : RunState) (id : Option String) :
    (finishTool l s id).1.attentions.filter (completionProtected id) =
      s.attentions.filter (completionProtected id) := by
  have hfirst := close_filter_protected s.attentions .resolved (completionTarget id) (completionProtected id)
    (by
      intro a hp
      have hn := (Bool.and_eq_true_iff.mp hp).2
      cases hc : completionTarget id a <;> simp_all)
    (by intro a; rfl)
  have hsecond := close_filter_protected
    (closeAttentions s.attentions .resolved (completionTarget id)) .resolved
    (weakCurrent s.currentTurn) (completionProtected id)
    (by
      intro a hp
      have hw : a.weak = false := by
        simpa only [completionProtected, decide_eq_true_eq] using (Bool.and_eq_true_iff.mp hp).1
      simp [weakCurrent, hw]) (by intro a; rfl)
  have hm := hsecond.trans hfirst
  simp only [finishTool]
  split <;> simpa [closeWhere, setActivity] using hm

-- FV-A11: late permission notifications cannot reopen a request after official evidence.
theorem late_permission_prompt_noop (l : Language) (s : RunState) (message : String)
    (h : s.permissionRequestSeen = true ∨ hasOpenApproval s.attentions = true) :
    permissionPrompt l s message = (s, {}) := by
  rcases h with h | h <;> simp [permissionPrompt, h]

-- FV-A12: notification-only CLIs get a weak, turn-scoped approval when it is fresh.
theorem fresh_notification_opens_weak (l : Language) (s : RunState) (message : String)
    (hs : s.permissionRequestSeen = false) (ha : hasOpenApproval s.attentions = false)
    (hf : hasOpenRequest s.attentions (notificationAttention s message false).requestId = false) :
    notificationAttention s message false ∈ (permissionPrompt l s message).1.attentions ∧
    (notificationAttention s message false).weak = true ∧
    (notificationAttention s message false).turnId = s.currentTurn := by
  have h := open_attention_fresh s {} (notificationAttention s message false) hf rfl
  simpa [permissionPrompt, hs, ha, setActivity, notificationAttention] using h

-- FV-A13: weak approvals from another turn survive completion of an unrelated tool.
theorem finish_tool_preserves_other_turn (l : Language) (s : RunState) (id : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (ht : a.turnId ≠ s.currentTurn)
    (hi : completionTarget id a = false) :
    a ∈ (finishTool l s id).1.attentions := by
  have hfirst := close_keeps_member s.attentions a .resolved (completionTarget id) ha hi
  have hsecond := close_keeps_member _ a .resolved (weakCurrent s.currentTurn) hfirst
    (by simp [weakCurrent, ht])
  simp only [finishTool]
  split <;> simpa [closeWhere, setActivity] using hsecond

theorem finish_tool_resolves_matching_or_weak (l : Language) (s : RunState) (id : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (ho : a.state = .open)
    (ht : completionTarget id a = true ∨ weakCurrent s.currentTurn a = true) :
    { a with state := AttentionState.resolved } ∈ (finishTool l s id).1.attentions := by
  have hm : { a with state := AttentionState.resolved } ∈ closeAttentions
      (closeAttentions s.attentions .resolved (completionTarget id)) .resolved (weakCurrent s.currentTurn) := by
    by_cases hi : completionTarget id a = true
    · exact close_keeps_nonopen _ _ .resolved _ (close_resolves_member _ a .resolved _ ha ho hi) (by simp)
    · have hfirst := close_keeps_member _ a .resolved _ ha (Bool.eq_false_iff.mpr hi)
      exact close_resolves_member _ a .resolved _ hfirst ho (ht.resolve_left hi)
  simp only [finishTool]
  split <;> simpa [closeWhere, setActivity] using hm

theorem stop_preserves_strong_other_turn (l : Language) (s : RunState) (prompt : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (ht : a.turnId ≠ s.currentTurn) (hw : a.weak = false) :
    a ∈ (applyHook l s prompt .stop).1.attentions := by
  have h := close_keeps_member s.attentions a .resolved
    (fun a => waitingKind a && (decide (a.turnId = s.currentTurn) || a.weak)) ha (by simp [ht, hw])
  simpa [applyHook, setActivity, closeWhere] using h

theorem stop_resolves_weak_waiting (l : Language) (s : RunState) (prompt : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (ho : a.state = .open)
    (hw : a.weak = true) (hk : waitingKind a = true) :
    { a with state := AttentionState.resolved } ∈ (applyHook l s prompt .stop).1.attentions := by
  have hm := close_resolves_member s.attentions a .resolved
    (fun a => waitingKind a && (decide (a.turnId = s.currentTurn) || a.weak)) ha ho (by simp [hw, hk])
  simpa [applyHook, closeWhere, setActivity] using hm

theorem input_prompt_keeps_approval_priority (l : Language) (s : RunState) (message : String)
    (a : Attention) (ha : a ∈ s.attentions) (ho : a.state = .open) (hk : a.kind = .approval)
    (hp : active s.process = true) :
    effectiveActivity (inputPrompt l s message).1 = .awaitingApproval := by
  have hm := open_attention_preserves_open s {} (notificationAttention s message true) a ha ho
  have hap : hasOpenApproval (openAttention s {} (notificationAttention s message true)).1.attentions = true := by
    simpa [hasOpenApproval, openApproval] using (show ∃ b ∈
      (openAttention s {} (notificationAttention s message true)).1.attentions,
      b.state = .open ∧ b.kind = .approval from ⟨a, hm, ho, hk⟩)
  have he := open_approval_priority (openAttention s {} (notificationAttention s message true)).1
    (by simpa only [open_attention_process] using hp) ⟨a, hm, ho, hk⟩
  simpa [inputPrompt, hap] using he

theorem close_where_seen (s : RunState) (fx : Effects) (to : AttentionState) (pred : Attention → Bool) :
    (closeWhere s fx to pred).1.permissionRequestSeen = s.permissionRequestSeen := by rfl

theorem set_activity_seen (s : RunState) (fx : Effects) (a : Activity) (reason : String) :
    (setActivity s fx a reason).1.permissionRequestSeen = s.permissionRequestSeen := by rfl

theorem open_attention_seen (s : RunState) (fx : Effects) (a : Attention) :
    (openAttention s fx a).1.permissionRequestSeen = s.permissionRequestSeen := by
  unfold openAttention
  split <;> rfl

theorem pre_tool_seen (l : Language) (s : RunState) (id : Option String) (name digest : String) :
    (preTool l s id name digest).1.permissionRequestSeen = s.permissionRequestSeen := by
  by_cases hc : hasOpenApproval
      (closeAttentions s.attentions .resolved (fun a => decide (a.kind = .input))) = true
  all_goals simp [preTool, closeWhere, setActivity, hc]

theorem finish_tool_seen (l : Language) (s : RunState) (id : Option String) :
    (finishTool l s id).1.permissionRequestSeen = s.permissionRequestSeen := by
  simp only [finishTool]
  split <;> rfl

theorem input_prompt_seen (l : Language) (s : RunState) (message : String) :
    (inputPrompt l s message).1.permissionRequestSeen = s.permissionRequestSeen := by
  simp only [inputPrompt]
  split <;> simpa only [set_activity_seen] using open_attention_seen s {} (notificationAttention s message true)

theorem permission_prompt_seen (l : Language) (s : RunState) (message : String) :
    (permissionPrompt l s message).1.permissionRequestSeen = s.permissionRequestSeen := by
  simp only [permissionPrompt]
  split
  · rfl
  · simpa only [set_activity_seen] using open_attention_seen s {} (notificationAttention s message false)

theorem fail_response_seen (l : Language) (s : RunState) (message : String) :
    (failResponse l s message).1.permissionRequestSeen = s.permissionRequestSeen := by
  simp only [failResponse, set_activity_seen, open_attention_seen, close_where_seen]

theorem request_permission_seen (l : Language) (s : RunState) (name digest summary : String) :
    (requestPermission l s name digest summary).1.permissionRequestSeen = true := by
  exact (request_permission_marks_waiting l s none name digest summary).2.1

theorem permission_seen_monotone (l : Language) (s : RunState) (prompt : Option String) (kind : Hook)
    (hs : s.permissionRequestSeen = true) :
    (applyHook l s prompt kind).1.permissionRequestSeen = true := by
  cases kind <;> simp only [applyHook, set_activity_seen, close_where_seen, pre_tool_seen,
    finish_tool_seen, request_permission_seen, input_prompt_seen, permission_prompt_seen,
    fail_response_seen, hs]
  split <;> simp [set_activity_seen, hs]

theorem permission_seen_after_hook (l : Language) (s : RunState) (seq : Option Int)
    (prompt : Option String) (kind : Hook) (hs : s.permissionRequestSeen = true) :
    (reduce l s (.hook seq prompt kind)).1.permissionRequestSeen = true := by
  by_cases hstale : isStale s.lastHookSeq seq = true
  · simp [reduce, reduceHook, hstale, hs]
  · by_cases hp : acceptsHooks s.process = true
    · simpa [reduce, reduceHook, hstale, hp] using permission_seen_monotone l
        { s with lastHookSeq := seq.or s.lastHookSeq } prompt kind hs
    · simp [reduce, reduceHook, hstale, hp, hs]

theorem permission_seen_hook_trace (l : Language) (s : RunState)
    (hooks : List (Option Int × Option String × Hook)) (hs : s.permissionRequestSeen = true) :
    (runHooks l s hooks).permissionRequestSeen = true := by
  induction hooks generalizing s with
  | nil => exact hs
  | cons h rest ih =>
    obtain ⟨seq, prompt, kind⟩ := h
    exact ih (reduceHook l s seq prompt kind).1 (permission_seen_after_hook l s seq prompt kind hs)

theorem late_prompt_after_trace_noop (l : Language) (s : RunState)
    (hooks : List (Option Int × Option String × Hook)) (message : String)
    (hs : s.permissionRequestSeen = true) :
    permissionPrompt l (runHooks l s hooks) message = (runHooks l s hooks, {}) := by
  exact late_permission_prompt_noop l _ message (.inl (permission_seen_hook_trace l s hooks hs))

-- FV-A14: session end makes waiting records stale, without treating them as answered.
theorem session_end_waiting_stale (l : Language) (s : RunState) (prompt reason : Option String)
    (a : Attention) (ha : a ∈ s.attentions) (ho : a.state = .open) (hw : waitingKind a = true) :
    { a with state := AttentionState.stale } ∈
      (applyHook l s prompt (.sessionEnd reason)).1.attentions := by
  simp only [applyHook, closeWhere, setActivity]
  exact List.mem_map.mpr ⟨a, ha, by simp [ho, hw]⟩

theorem stop_failure_process_and_activity (l : Language) (s : RunState)
    (prompt : Option String) (message : String) :
    (applyHook l s prompt (.stopFailure message)).1.process = s.process ∧
    (applyHook l s prompt (.stopFailure message)).1.activity = .responseFinished := by
  simp [applyHook, failResponse, setActivity, open_attention_process, closeWhere]

theorem stop_failure_preserves_other_turn (l : Language) (s : RunState)
    (prompt : Option String) (message : String) (a : Attention)
    (ha : a ∈ s.attentions) (ho : a.state = .open) (ht : a.turnId ≠ s.currentTurn) :
    a ∈ (applyHook l s prompt (.stopFailure message)).1.attentions := by
  have hm := close_keeps_member s.attentions a .resolved
    (fun a => waitingKind a && decide (a.turnId = s.currentTurn)) ha (by simp [ht])
  simp only [applyHook, failResponse, setActivity]
  apply open_attention_preserves_open
  · simpa only [closeWhere] using hm
  · exact ho

end Yoke.Activity
