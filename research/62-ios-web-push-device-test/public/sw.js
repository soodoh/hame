// Service worker for the Stead device test.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

const report = (o) => fetch("/api/log", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ from: "sw", ...o }) }).catch(() => {});

self.addEventListener("push", (event) => {
  let data = {};
  try { data = event.data ? event.data.json() : {}; } catch {}

  if (data.kind === "withdraw") {
    // Test 4: close every delivered notification from the SW, then show a replacement.
    event.waitUntil((async () => {
      const before = await self.registration.getNotifications();
      before.forEach((n) => n.close());
      const after = await self.registration.getNotifications();
      await report({ test: "withdraw", before: before.length, after: after.length, titles: before.map((n) => n.title) });
      await self.registration.showNotification("Stead withdraw test", {
        body: `SW saw ${before.length} delivered, closed them; ${after.length} remain per API. Check Notification Center.`,
        tag: "withdraw-result",
        data: { url: "/item/withdraw-result" },
      });
    })());
    return;
  }

  if (data.kind === "classic") {
    event.waitUntil((async () => {
      await self.registration.showNotification(data.title, { body: data.body, tag: data.tag, data: { url: data.url } });
      if (self.navigator.setAppBadge) await self.navigator.setAppBadge(data.badge);
      await report({ test: "classic-received", tag: data.tag });
    })());
    return;
  }

  // Declarative push: let the browser show it as-is. Record that the SW was woken at all.
  event.waitUntil(report({ test: "declarative-sw-push-event", hasNotificationProp: "notification" in event, title: data.notification?.title }));
});

self.addEventListener("notificationclick", (event) => {
  const url = event.notification.data?.url ?? event.notification.navigate ?? "/";
  event.notification.close();
  event.waitUntil((async () => {
    await report({ test: "notificationclick", url, title: event.notification.title });
    const wins = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    for (const w of wins) {
      if ("navigate" in w) { await w.navigate(url); return w.focus(); }
    }
    return self.clients.openWindow(url);
  })());
});
