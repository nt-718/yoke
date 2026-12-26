// タスクのお気に入り（DEC-20261205-favorite-tasks）の切り替え。左の一覧の行とタスク詳細で使う。版は上げない（task_set_favorite）。
// 記号は CSS で描き、行の文字（検索・読み上げの名前）に混ぜない。
import { call, errorMessage } from "../../shared/api/ipc";
import { useUi } from "../../app/navigation/store";
import { tr } from "../../shared/i18n";

export function FavoriteToggle({ taskId, on, className = "" }: { taskId: string; on: boolean; className?: string }) {
  const toast = useUi((s) => s.toast);
  const label = on ? tr("お気に入りから外す", "Remove from favorites") : tr("お気に入りにする（サイドメニューの先頭に出す）", "Add to favorites (shown at the top of the side menu)");
  return (
    <button
      type="button"
      className={`fav-toggle${on ? " on" : ""} ${className}`}
      aria-pressed={on}
      aria-label={label}
      title={label}
      onClick={(e) => {
        e.stopPropagation();
        call("task_set_favorite", { id: taskId, on: !on }).catch((err) => toast("error", errorMessage(err)));
      }}
    />
  );
}
