import { afterEach, expect, it, vi } from "vitest";
import { useNotifications } from "./store";

afterEach(() => {
  vi.useRealTimers();
  useNotifications.setState({ toasts: [] });
});

it("新しい5件だけを残し、手動で閉じても次の通知は消えない", () => {
  vi.useFakeTimers();
  const { toast, dismissToast } = useNotifications.getState();
  for (let i = 0; i < 5; i++) toast("info", String(i));
  toast("error", "failure");
  const visible = () => useNotifications.getState().toasts;
  expect(visible().map((t) => t.text)).toEqual(["1", "2", "3", "4", "failure"]);
  dismissToast(visible()[0].id);
  expect(visible()).toHaveLength(4);
  vi.advanceTimersByTime(4000);
  expect(visible().map((t) => t.text)).toEqual(["failure"]);
  vi.advanceTimersByTime(4000);
  expect(visible()).toHaveLength(0);
});
