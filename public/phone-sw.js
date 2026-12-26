// スマホの画面の通知を受ける部品（DEC-20261226-phone-alerts）。画面を閉じていても、ブラウザがここを動かす。
// 出すのは、本体が暗号化して送った種類とタスク名だけ。画面のファイルの保存（オフライン）はしない。
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

self.addEventListener("push", (e) => {
  let d = {};
  try {
    d = e.data.json();
  } catch {
    // 読めなくても、届いたことは出す（出さないと、ブラウザが通知を止める）
  }
  const run = typeof d.run === "string" ? d.run : null;
  // 同じ会話の通知は1つにまとめ、新しいものでもう一度知らせる
  e.waitUntil(self.registration.showNotification(d.title || "yoke", { body: d.body || "", icon: "/phone-icon-180.png", tag: run ?? "yoke", renotify: true, data: { run } }));
});

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const run = e.notification.data?.run ?? null;
  e.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((all) => {
      if (all.length === 0) return self.clients.openWindow(run ? `/#/run/${encodeURIComponent(run)}` : "/");
      // 開いている画面には、行き先だけを伝える（書きかけを消さない）
      if (run) all[0].postMessage({ openRun: run });
      return all[0].focus();
    }),
  );
});
