// 集計の「今日」。設定のタイムゾーン（Rust が 0:00 の境目に使うもの）で日付を決める（DEC-20261212-today-by-timezone）。
import { call } from "./api/ipc";
import { dateInZone } from "./format";
import { useQuery } from "./api/useQuery";

/** 設定のタイムゾーンでの今日（YYYY-MM-DD）。設定を読めるまでは Mac の日付 */
export function useToday(): string {
  const settings = useQuery(["settings"], () => call<any>("settings_get"), []);
  return dateInZone(settings.data?.timezone);
}
