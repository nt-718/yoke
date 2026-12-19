import Lean
import Yoke.Activity.Properties
import Yoke.Activity.ApprovalProperties
import Yoke.Activity.Codec

open Lean Elab Command

-- Required theorem names are checked even if somebody removes an import or a proof.
-- Audit every declaration owned by a Yoke module, including private helpers.
run_elab do
  let required : Array (String × Array Name) := #[
    ("FV-A01", #[``Yoke.Activity.inactive_unknown]),
    ("FV-A02", #[``Yoke.Activity.open_approval_priority, ``Yoke.Activity.waiting_iff_open_request]),
    ("FV-A03", #[``Yoke.Activity.stale_hook_unchanged]),
    ("FV-A04", #[``Yoke.Activity.terminal_hook_preserves, ``Yoke.Activity.terminal_hook_trace_preserves]),
    ("FV-A05", #[``Yoke.Activity.stop_is_response_finished]),
    ("FV-A06", #[``Yoke.Activity.idle_preserves_working, ``Yoke.Activity.idle_no_new_completion_or_approval]),
    ("FV-A07", #[``Yoke.Activity.close_missing_noop, ``Yoke.Activity.close_unrelated_preserved,
      ``Yoke.Activity.close_unrelated_records_equal, ``Yoke.Activity.close_effects_target_only,
      ``Yoke.Activity.close_remaining_approval]),
    ("FV-A08", #[``Yoke.Activity.accepted_hook, ``Yoke.Activity.matching_tool_matches,
      ``Yoke.Activity.latest_matching_tool, ``Yoke.Activity.unmatched_permission_id,
      ``Yoke.Activity.linked_permission_id, ``Yoke.Activity.request_permission_marks_waiting,
      ``Yoke.Activity.fresh_permission_opens, ``Yoke.Activity.fresh_permission_waiting]),
    ("FV-A09", #[``Yoke.Activity.pre_tool_preserves_approval,
      ``Yoke.Activity.pre_tool_resolves_input, ``Yoke.Activity.pre_tool_pending_bound]),
    ("FV-A10", #[``Yoke.Activity.finish_tool_preserves_strong_other,
      ``Yoke.Activity.finish_tool_keeps_approval_priority, ``Yoke.Activity.finish_tool_strong_other_records]),
    ("FV-A11", #[``Yoke.Activity.late_permission_prompt_noop,
      ``Yoke.Activity.permission_seen_monotone, ``Yoke.Activity.late_prompt_after_trace_noop]),
    ("FV-A12", #[``Yoke.Activity.fresh_notification_opens_weak,
      ``Yoke.Activity.input_prompt_keeps_approval_priority]),
    ("FV-A13", #[``Yoke.Activity.finish_tool_preserves_other_turn,
      ``Yoke.Activity.stop_preserves_strong_other_turn, ``Yoke.Activity.finish_tool_resolves_matching_or_weak,
      ``Yoke.Activity.stop_resolves_weak_waiting]),
    ("FV-A14", #[``Yoke.Activity.session_end_waiting_stale,
      ``Yoke.Activity.stop_failure_process_and_activity, ``Yoke.Activity.stop_failure_preserves_other_turn])]
  let env ← getEnv
  let allowed : Array Name := #[``propext, ``Classical.choice, ``Quot.sound]
  for (id, names) in required do
    for name in names do
      unless (env.find? name).any ConstantInfo.isTheorem do
        throwError "{id}: required theorem missing: {name}"
  let mut count : Nat := 0
  for (name, _) in env.constants do
    let owned := match env.getModuleIdxFor? name with
      | some index => (`Yoke).isPrefixOf env.header.moduleNames[index.toNat]!
      | none => (`Yoke).isPrefixOf name
    if owned then
      for ax in (← collectAxioms name) do
        unless allowed.contains ax do
          throwError "unapproved axiom {ax} in {name}"
      count := count + 1
  logInfo m!"Axiom audit: {count} declarations; all {required.size} FV groups present; only standard axioms"
