import Lean
import Yoke.Activity.Model

namespace Yoke.Activity
open Lean

private def enumFromJson (name : String) (entries : List (String × α)) (j : Json) : Except String α := do
  let code ← fromJson? j
  match entries.find? (fun entry => entry.1 == code) with
  | some (_, value) => return value
  | none => throw s!"unknown {name}: {code}"

instance : FromJson Process := ⟨enumFromJson "process" [
  ("starting", .starting), ("running", .running), ("stopping", .stopping),
  ("exited", .exited), ("failed", .failed), ("lost", .lost)]⟩
instance : ToJson Process := ⟨fun p => toJson (match p with
  | .starting => "starting" | .running => "running" | .stopping => "stopping"
  | .exited => "exited" | .failed => "failed" | .lost => "lost")⟩

instance : FromJson Activity := ⟨enumFromJson "activity" [
  ("unknown", .unknown), ("working", .working), ("awaiting_approval", .awaitingApproval),
  ("awaiting_input", .awaitingInput), ("response_finished", .responseFinished)]⟩
instance : ToJson Activity := ⟨fun a => toJson (match a with
  | .unknown => "unknown" | .working => "working" | .awaitingApproval => "awaiting_approval"
  | .awaitingInput => "awaiting_input" | .responseFinished => "response_finished")⟩

instance : FromJson AttentionKind := ⟨enumFromJson "attention kind" [
  ("approval", .approval), ("input", .input), ("error", .error), ("review", .review)]⟩
instance : ToJson AttentionKind := ⟨fun k => toJson (match k with
  | .approval => "approval" | .input => "input" | .error => "error" | .review => "review")⟩

instance : FromJson AttentionState := ⟨enumFromJson "attention state" [
  ("open", .open), ("resolved", .resolved), ("dismissed", .dismissed), ("stale", .stale)]⟩
instance : ToJson AttentionState := ⟨fun s => toJson (match s with
  | .open => "open" | .resolved => "resolved" | .dismissed => "dismissed" | .stale => "stale")⟩

instance : FromJson Outcome := ⟨enumFromJson "outcome" [
  ("answered", .answered), ("denied", .denied), ("stopped", .stopped), ("vanished", .vanished)]⟩
instance : FromJson Language := ⟨enumFromJson "language" [("ja", .ja), ("en", .en)]⟩

deriving instance FromJson, ToJson for Attention, PendingTool, RunState
deriving instance ToJson for Effects

private def field [FromJson α] (j : Json) (key : String) : Except String α :=
  j.getObjValAs? α key

private def i64 (value : Option Int) : Except String (Option Int) :=
  if value.all (fun n => decide (-9223372036854775808 ≤ n ∧ n ≤ 9223372036854775807)) then
    .ok value
  else .error "integer outside Rust i64 range"

structure HookData where
  toolUseId : Option String := none
  toolName : String := ""
  inputDigest : String := ""
  summary : String := ""
  message : String := ""
  source : Option String := none
  reason : Option String := none
  notificationType : Option String := none

private def fieldD [FromJson α] (j : Json) (key : String) (fallback : α) : Except String α :=
  match j.getObjVal? key with
  | .ok value => fromJson? value
  | .error _ => .ok fallback

instance : FromJson HookData where
  fromJson? j := do
    let _ ← j.getObj?
    return {
      toolUseId := ← fieldD j "toolUseId" none
      toolName := ← fieldD j "toolName" ""
      inputDigest := ← fieldD j "inputDigest" ""
      summary := ← fieldD j "summary" ""
      message := ← fieldD j "message" ""
      source := ← fieldD j "source" none
      reason := ← fieldD j "reason" none
      notificationType := ← fieldD j "notificationType" none }

private def notificationHook (kind : Option String) (message : String) : Except String Hook :=
  match kind with
  | some "permission_prompt" => .ok (.permissionPrompt message)
  | some "elicitation_dialog" | some "elicitation_url_dialog" | some "agent_needs_input" =>
    .ok (.inputPrompt message)
  | some "idle_prompt" => .ok .idlePrompt
  | _ => .error s!"Notification:{kind.getD "<none>"}"

private def readHook (name : String) (d : HookData) : Except String Hook :=
  match name with
  | "UserPromptSubmit" => .ok .userPromptSubmit
  | "Stop" => .ok .stop
  | "idle_prompt" => .ok .idlePrompt
  | "SessionStart" => .ok (.sessionStart d.source)
  | "PreToolUse" => .ok (.preToolUse d.toolUseId d.toolName d.inputDigest)
  | "PermissionRequest" => .ok (.permissionRequest d.toolName d.inputDigest d.summary)
  | "PostToolUse" => .ok (.postToolUse d.toolUseId)
  | "PostToolUseFailure" => .ok (.postToolUseFailure d.toolUseId)
  | "PermissionDenied" => .ok (.permissionDenied d.toolUseId)
  | "StopFailure" => .ok (.stopFailure d.message)
  | "SessionEnd" => .ok (.sessionEnd d.reason)
  | "Notification" => notificationHook d.notificationType d.message
  | "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" =>
    notificationHook (some name) d.message
  | _ => .error name

private def readSignal (j : Json) : Except String (Sum String Signal) := do
  let kind : String ← field j "kind"
  match kind with
  | "processRunning" => return .inr .processRunning
  | "processExited" =>
    return .inr (.processExited (← field j "expected") (← i64 (← field j "exitCode")))
  | "processFailed" => return .inr (.processFailed (← field j "message"))
  | "processLost" => return .inr .processLost
  | "permissionClosed" =>
    return .inr (.permissionClosed (← field j "requestId") (← field j "outcome"))
  | "hook" =>
    let seq ← i64 (← field j "seq")
    let prompt ← field j "promptId"
    let name : String ← field j "name"
    let data : HookData ← match j.getObjVal? "data" with
      | .ok value => fromJson? value
      | .error _ => pure {}
    match readHook name data with
    | .ok h => return .inr (.hook seq prompt h)
    | .error name => return .inl name
  | _ => throw s!"unknown signal kind: {kind}"

private def snapshot (s : RunState) : List (String × Json) := [
  ("state", toJson s), ("effectiveActivity", toJson (effectiveActivity s)),
  ("waitingForAnswer", toJson (isWaitingForAnswer s))]

def runCase (j : Json) : Except String Json := do
  let id : String ← field j "id"
  let lang : Language ← field j "lang"
  let mut state : RunState ← field j "initial"
  let _ ← i64 state.lastHookSeq
  let initial := Json.mkObj (snapshot state)
  let signals : Array Json ← field j "signals"
  let mut steps : Array Json := #[]
  let mut unsupported := Json.null
  for index in [:signals.size] do
    match ← readSignal signals[index]! with
    | .inl name =>
      unsupported := Json.mkObj [("index", toJson index), ("name", toJson name)]
      break
    | .inr signal =>
      let (next, fx) := reduce lang state signal
      state := next
      steps := steps.push (Json.mkObj (snapshot state ++ [("effects", toJson fx)]))
  return Json.mkObj [("id", toJson id), ("initial", initial),
    ("steps", toJson steps), ("unsupported", unsupported)]

end Yoke.Activity
