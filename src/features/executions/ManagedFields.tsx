// 管理実行で始めるかの選択（DEC-20261226-task-orchestration）。「新しい作業」と起動ダイアログで同じものを使う。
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
        label={tr("管理実行", "Managed task")}
        hint={tr("親のAIが計画し、工程ごとに担当のAIを起動します。合格と完了は yoke が判定します。通常より多くの利用枠を使います", "A parent AI plans the work and starts a worker AI for each step. yoke judges what passes and when it's complete. Uses more of your quota than a normal start")}
      />
      {value && (
        <div className="managed-options">
          <Toggle checked={value.confirmPlan} onChange={(v) => set({ confirmPlan: v })} label={tr("計画を確認", "Review the plan")} hint={tr("始める前に、仕様と計画を画面で確かめます", "You review the spec and plan before work starts")} />
          <Toggle checked={value.finalApproval} onChange={(v) => set({ finalApproval: v })} label={tr("完了を承認", "Approve completion")} hint={tr("条件がすべてそろった後、成果物を見て完了にします", "After every condition is met, you look at the results and complete it")} />
          <Toggle checked={!value.autoDelegate} onChange={(v) => set({ autoDelegate: !v })} label={tr("担当の起動を毎回確認", "Confirm each worker")} hint={tr("外していても、権限を緩めるエージェントは確認します", "Even when off, agents that loosen permissions are confirmed")} />
        </div>
      )}
    </div>
  );
}
