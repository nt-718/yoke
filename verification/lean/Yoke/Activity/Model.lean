import Std

/-!
Executable specification of the lifecycle and approval hooks in domain/activity.rs.
All fields are retained, including reason strings used by set_activity.
Unsupported hooks are rejected by the wire protocol, not interpreted as no-ops.
-/
namespace Yoke.Activity

inductive Process where
  | starting | running | stopping | exited | failed | lost
  deriving DecidableEq, Repr

inductive Activity where
  | unknown | working | awaitingApproval | awaitingInput | responseFinished
  deriving DecidableEq, Repr

inductive AttentionKind where
  | approval | input | error | review
  deriving DecidableEq, Repr

inductive AttentionState where
  | open | resolved | dismissed | stale
  deriving DecidableEq, Repr

inductive Outcome where
  | answered | denied | stopped | vanished
  deriving DecidableEq, Repr

inductive Language where
  | ja | en
  deriving DecidableEq, Repr

structure Attention where
  requestId : String
  kind : AttentionKind
  state : AttentionState
  summary : String
  turnId : Option String
  weak : Bool
  deriving DecidableEq, Repr

structure PendingTool where
  toolUseId : String
  toolName : String
  inputDigest : String
  deriving DecidableEq, Repr

structure RunState where
  process : Process := .starting
  activity : Activity := .unknown
  reason : Option String := none
  source : Option String := none
  lastHookSeq : Option Int := none
  currentTurn : Option String := none
  permissionRequestSeen : Bool := false
  pendingTools : List PendingTool := []
  attentions : List Attention := []
  deriving DecidableEq, Repr

structure Effects where
  permissionRequestId : Option String := none
  activityChanged : Option (Activity × String) := none
  opened : List Attention := []
  closed : List (String × AttentionState) := []
  ignoredAsStale : Bool := false
  deriving DecidableEq, Repr

inductive Hook where
  | userPromptSubmit | stop | idlePrompt
  | sessionStart (source : Option String)
  | preToolUse (id : Option String) (name digest : String)
  | permissionRequest (name digest summary : String)
  | postToolUse (id : Option String)
  | postToolUseFailure (id : Option String)
  | permissionDenied (id : Option String)
  | permissionPrompt (message : String)
  | inputPrompt (message : String)
  | stopFailure (message : String)
  | sessionEnd (reason : Option String)
  deriving DecidableEq, Repr

inductive Signal where
  | processRunning
  | processExited (expected : Bool) (exitCode : Option Int)
  | processFailed (message : String)
  | processLost
  | permissionClosed (requestId : String) (outcome : Outcome)
  | hook (seq : Option Int) (promptId : Option String) (kind : Hook)
  deriving DecidableEq, Repr

def active (p : Process) : Bool := decide (p = .running ∨ p = .stopping)

def acceptsHooks (p : Process) : Bool := decide (p = .starting) || active p

def openApproval (a : Attention) : Bool :=
  decide (a.state = .open ∧ a.kind = .approval)

def waitingKind (a : Attention) : Bool := decide (a.kind = .approval ∨ a.kind = .input)

def hasOpenApproval (as : List Attention) : Bool := as.any openApproval

def isWaitingForAnswer (s : RunState) : Bool :=
  s.attentions.any (fun a => decide (a.state = .open) && waitingKind a)

def effectiveActivity (s : RunState) : Activity :=
  if active s.process then
    if hasOpenApproval s.attentions then .awaitingApproval else s.activity
  else .unknown

def closeAttentions (as : List Attention) (to : AttentionState)
    (pred : Attention → Bool) : List Attention :=
  as.map (fun a => if a.state = .open ∧ pred a = true then { a with state := to } else a)

def closeWhere (s : RunState) (fx : Effects) (to : AttentionState)
    (pred : Attention → Bool) : RunState × Effects :=
  ({ s with attentions := closeAttentions s.attentions to pred },
   { fx with closed := fx.closed ++ ((s.attentions.filter
       (fun a => decide (a.state = .open) && pred a)).map (fun a => (a.requestId, to))) })

def setActivity (s : RunState) (fx : Effects) (a : Activity) (reason : String) :
    RunState × Effects :=
  ({ s with activity := a, reason := some reason, source := some "hook" },
   if s.activity ≠ a ∨ s.reason ≠ some reason then
     { fx with activityChanged := some (a, reason) }
   else fx)

def dropFirstClosed : List Attention → List Attention
  | [] => []
  | a :: rest => if a.state ≠ .open then rest else a :: dropFirstClosed rest

def openAttention (s : RunState) (fx : Effects) (a : Attention) : RunState × Effects :=
  if s.attentions.any (fun b => decide (b.requestId = a.requestId ∧ b.state = .open)) then
    (s, fx)
  else
    let as := s.attentions.filter (fun b => decide (b.requestId ≠ a.requestId)) ++ [a]
    ({ s with attentions := if as.length > 64 then dropFirstClosed as else as },
     { fx with opened := fx.opened ++ [a] })

def text (l : Language) (ja en : String) : String := if l = .ja then ja else en

def closeReason (l : Language) : Outcome → Activity × String
  | .answered => (.working, text l "チャットで回答" "Answered in chat")
  | .denied => (.working, text l "チャットで拒否" "Denied in chat")
  | .stopped => (.awaitingInput, text l "チャットで拒否して停止" "Denied and stopped in chat")
  | .vanished => (.unknown, text l "承認の画面が閉じました（端末での中断など）"
      "The approval screen closed (for example, interrupted in the terminal)")

def hasOpenRequest (as : List Attention) (id : String) : Bool :=
  as.any (fun a => decide (a.requestId = id ∧ a.state = .open))

def permissionClosed (l : Language) (s : RunState) (id : String) (o : Outcome) :
    RunState × Effects :=
  if hasOpenRequest s.attentions id then
    let (s', fx) := closeWhere s {} .resolved (fun a => decide (a.requestId = id))
    if hasOpenApproval s'.attentions then (s', fx)
    else
      let (a, reason) := closeReason l o
      setActivity s' fx a reason
  else (s, {})

def toolMatches (p : PendingTool) (name digest : String) : Bool :=
  decide (p.toolName = name ∧ p.inputDigest = digest)

def matchingTool (tools : List PendingTool) (name digest : String) : Option PendingTool :=
  tools.reverse.find? (fun p => toolMatches p name digest)

def permissionId (s : RunState) (name digest : String) : String :=
  match matchingTool s.pendingTools name digest with
  | some p => s!"tool:{p.toolUseId}"
  | none => s!"perm:{s.currentTurn.getD "-"}:{digest}"

def permissionAttention (s : RunState) (name digest summary : String) : Attention := {
  requestId := permissionId s name digest, kind := .approval, state := .open,
  summary := summary, turnId := s.currentTurn, weak := false }

def requestPermission (l : Language) (s : RunState) (name digest summary : String) :
    RunState × Effects :=
  let id := permissionId s name digest
  let (s, fx) := openAttention { s with permissionRequestSeen := true }
    { permissionRequestId := some id } (permissionAttention s name digest summary)
  setActivity s fx .awaitingApproval (text l "承認要求（PermissionRequest）" "Approval request (PermissionRequest)")

def preTool (l : Language) (s : RunState) (id : Option String) (name digest : String) :
    RunState × Effects :=
  let tools := match id with
    | none => s.pendingTools
    | some id =>
      let tools := s.pendingTools ++ [{ toolUseId := id, toolName := name, inputDigest := digest }]
      if tools.length > 32 then tools.tail else tools
  let (s, fx) := closeWhere { s with pendingTools := tools } {} .resolved
    (fun a => decide (a.kind = .input))
  if hasOpenApproval s.attentions then (s, fx)
  else setActivity s fx .working (text l "ツール実行" "Running a tool")

def completionTarget (id : Option String) (a : Attention) : Bool :=
  id.any (fun t => decide (a.requestId = s!"tool:{t}"))

def weakCurrent (turn : Option String) (a : Attention) : Bool :=
  a.weak && decide (a.kind = .approval ∧ a.turnId = turn)

def finishTool (l : Language) (s : RunState) (id : Option String) : RunState × Effects :=
  let (s, fx) := closeWhere s {} .resolved (completionTarget id)
  let s := { s with pendingTools := (s.pendingTools.filter
    (fun p => !id.any (fun t => decide (p.toolUseId = t)))) }
  let (s, fx) := closeWhere s fx .resolved (weakCurrent s.currentTurn)
  if hasOpenApproval s.attentions then (s, fx)
  else setActivity s fx .working (text l "ツール完了" "Tool finished")

-- Mirror the existing UTF-8/UInt64 identifier helper. No injectivity assumption.
def short (message : String) : String :=
  let h := message.toUTF8.foldl (fun (h : UInt64) b => (h ^^^ b.toUInt64) * 1099511628211)
    1469598103934665603
  String.ofList ((List.range 16).reverse.map (fun i =>
    "0123456789abcdef".toList[(h.toNat / 16 ^ i) % 16]!))

def notificationAttention (s : RunState) (message : String) (input : Bool) : Attention := {
  requestId := s!"{if input then "input" else "notif"}:{s.currentTurn.getD "-"}:{short message}",
  kind := if input then .input else .approval, state := .open,
  summary := message, turnId := s.currentTurn, weak := true }

def permissionPrompt (l : Language) (s : RunState) (message : String) : RunState × Effects :=
  if s.permissionRequestSeen || hasOpenApproval s.attentions then (s, {})
  else
    let (s, fx) := openAttention s {} (notificationAttention s message false)
    setActivity s fx .awaitingApproval (text l "承認要求（Notification）" "Approval request (Notification)")

def inputPrompt (l : Language) (s : RunState) (message : String) : RunState × Effects :=
  let (s, fx) := openAttention s {} (notificationAttention s message true)
  if hasOpenApproval s.attentions then (s, fx)
  else setActivity s fx .awaitingInput (text l "入力要求（Notification）" "Input request (Notification)")

def failResponse (l : Language) (s : RunState) (message : String) : RunState × Effects :=
  let (s, fx) := closeWhere s {} .resolved (fun a =>
    waitingKind a && decide (a.turnId = s.currentTurn))
  let (s, fx) := openAttention s fx {
    requestId := s!"stop-failure:{s.currentTurn.getD "-"}", kind := .error, state := .open,
    summary := if message.isEmpty then text l "応答がエラーで終了しました" "The response ended with an error" else message,
    turnId := s.currentTurn, weak := false }
  setActivity s fx .responseFinished (text l "応答がエラーで終了（StopFailure）" "Response ended with an error (StopFailure)")

def applyHook (l : Language) (s : RunState) (prompt : Option String) : Hook → RunState × Effects
  | .sessionStart source =>
    let reason := match source with
      | some "resume" => text l "セッション再開（詳細状態はプロンプト送信後に取得）" "Session resumed (details available after a prompt)"
      | some "clear" => text l "会話クリア" "Conversation cleared"
      | some "compact" => text l "コンテキスト圧縮後" "After context compaction"
      | _ => text l "セッション開始（詳細状態はプロンプト送信後に取得）" "Session started (details available after a prompt)"
    setActivity { s with currentTurn := none } {} .unknown reason
  | .preToolUse id name digest => preTool l s id name digest
  | .permissionRequest name digest summary => requestPermission l s name digest summary
  | .postToolUse id | .postToolUseFailure id | .permissionDenied id => finishTool l s id
  | .permissionPrompt message => permissionPrompt l s message
  | .inputPrompt message => inputPrompt l s message
  | .stopFailure message => failResponse l s message
  | .sessionEnd reason =>
    let (s, fx) := closeWhere s {} .stale waitingKind
    setActivity s fx .unknown
      (text l (s!"セッション終了（{reason.getD "other"}）") (s!"Session ended ({reason.getD "other"})"))
  | .userPromptSubmit =>
    let previous := s.currentTurn
    let s := { s with currentTurn := prompt }
    let (s, fx) := closeWhere s {} .resolved (fun a =>
      waitingKind a && decide (a.turnId ≠ prompt ∨ a.turnId = previous))
    let (s, fx) := closeWhere s fx .resolved (fun a =>
      decide (a.kind = .error) && a.requestId.startsWith "stop-failure")
    setActivity { s with pendingTools := [] } fx .working
      (text l "プロンプト送信" "Prompt sent")
  | .stop =>
    let (s, fx) := closeWhere s {} .resolved (fun a =>
      waitingKind a && (decide (a.turnId = s.currentTurn) || a.weak))
    setActivity { s with pendingTools := [] } fx .responseFinished
      (text l "応答終了（Stop）" "Response finished (Stop)")
  | .idlePrompt =>
    if s.activity = .unknown then
      setActivity s {} .awaitingInput (text l "入力待ち（idle通知）" "Waiting for input (idle notification)")
    else (s, {})

def isStale (previous incoming : Option Int) : Bool :=
  match previous, incoming with
  | some last, some seq => decide (seq < last)
  | _, _ => false

def reduceHook (l : Language) (s : RunState) (seq : Option Int) (prompt : Option String)
    (kind : Hook) : RunState × Effects :=
  if isStale s.lastHookSeq seq then (s, { ignoredAsStale := true })
  else
    let s := { s with lastHookSeq := seq.or s.lastHookSeq }
    if acceptsHooks s.process then applyHook l s prompt kind
    else (s, { ignoredAsStale := true })

def endProcess (s : RunState) (p : Process) (error : Option (String × String)) :
    RunState × Effects :=
  let (s, fx) := closeWhere { s with process := p } {} .stale waitingKind
  let s := { s with pendingTools := [] }
  match error with
  | none => (s, fx)
  | some (id, message) => openAttention s fx {
      requestId := id, kind := .error, state := .open, summary := message,
      turnId := none, weak := false }

def reduce (l : Language) (s : RunState) : Signal → RunState × Effects
  | .processRunning => ({ s with process := .running }, {})
  | .processExited expected code =>
    let error := if !expected && code ≠ some 0 then
      some ("process:exit", match code with
        | some c => text l (s!"プロセスが終了コード{c}で終了しました") (s!"The process exited with code {c}")
        | none => text l "プロセスがシグナルで終了しました" "The process was ended by a signal")
      else none
    endProcess s .exited error
  | .processFailed message => endProcess s .failed (some ("process:failed", message))
  | .processLost => endProcess s .lost none
  | .permissionClosed id o => permissionClosed l s id o
  | .hook seq prompt kind => reduceHook l s seq prompt kind

end Yoke.Activity
