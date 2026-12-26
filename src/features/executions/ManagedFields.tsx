// 任せるかの選択（DEC-20261226-hand-off。仕組みは DEC-20261226-task-orchestration）。「新しい作業」と起動ダイアログで同じものを使う。
import { tr } from "../../shared/i18n";
import { Toggle } from "../../shared/ui";
import { DEFAULT_POLICY, type ManagedPolicy } from "./model";

export function ManagedFields({ value, onChange }: { value: ManagedPolicy | null; onChange: (v: ManagedPolicy | null) => void }) {
  const set = (patch: Partial<ManagedPolicy>) => value && onChange({ ...value, ...patch });
  return (
    <div className="managed-fields">
      <Toggle
        checked={!!value}
        onChange={(on) => onChange(on ? DEFAULT_POLICY : null)}
        label={tr("任せる", "Hand off")}
        hint={tr("まとめ役のAIが進め方を決め、工程ごとに担当のAIへ頼みます。声をかけるのは、あなたにしか決められないときだけです。通常より多くの利用枠を使います", "A lead AI plans the work and gives each step to a worker AI. You're only asked when it's something only you can decide. Uses more of your quota than a normal start")}
      />
      {value && (
        <>
          <div className="managed-options">
            <Toggle checked={value.confirmPlan} onChange={(v) => set({ confirmPlan: v })} label={tr("始める前に進め方を見る", "See the plan first")} hint={tr("始める前に、目的と工程を確かめます", "You check the goal and steps before work starts")} />
            <Toggle checked={value.finalApproval} onChange={(v) => set({ finalApproval: v })} label={tr("できあがりを見てから完了", "Check before it's done")} hint={tr("条件がすべてそろった後、結果を見て完了にします", "After every condition is met, you look at the results and call it done")} />
            <Toggle checked={!value.autoDelegate} onChange={(v) => set({ autoDelegate: !v })} label={tr("担当に頼むたびに確認", "Confirm each worker")} hint={tr("外していても、権限を緩めるエージェントは確認します", "Even when off, agents that loosen permissions are confirmed")} />
          </div>
          <div className="dim small managed-note">{tr("main へのマージ・push・公開・削除・外への送信は、頼んでいなければ、そのつど聞くように伝えます", "The AI is told to ask each time before merging to main, pushing, publishing, deleting or sending anything out, unless you asked for it")}</div>
        </>
      )}
    </div>
  );
}
