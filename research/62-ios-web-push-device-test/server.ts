// Throwaway device test for "Test the Home Screen web app on the owner's iPhone and Watch"
// (soodoh/stead#62). Not Stead code. Run with: bun install && bun server.ts
// Serve it over HTTPS (e.g. `tailscale serve --bg 8062`), then open it on the iPhone.
import { mkdirSync, existsSync, readFileSync, writeFileSync, appendFileSync } from "node:fs";
import { join } from "node:path";
import webpush from "web-push";

const PORT = Number(process.env.PORT ?? 8062);
const DATA = join(import.meta.dir, ".data");
const PUBLIC = join(import.meta.dir, "public");
mkdirSync(DATA, { recursive: true });

const vapidPath = join(DATA, "vapid.json");
if (!existsSync(vapidPath)) writeFileSync(vapidPath, JSON.stringify(webpush.generateVAPIDKeys()));
const vapid = JSON.parse(readFileSync(vapidPath, "utf8"));
// Apple rejects localhost-ish subjects with 403 BadJwtToken.
webpush.setVapidDetails(process.env.VAPID_SUBJECT ?? "mailto:stead-device-test@example.org", vapid.publicKey, vapid.privateKey);

const subPath = join(DATA, "subscription.json");
const logPath = join(DATA, "results.jsonl");
const log = (entry: object) => {
  const line = JSON.stringify({ at: new Date().toISOString(), ...entry });
  appendFileSync(logPath, line + "\n");
  console.log(line);
};

let badge = 0;

async function send(origin: string, kind: string, delaySec: number) {
  if (!existsSync(subPath)) throw new Error("no subscription yet: tap Subscribe in the app first");
  const sub = JSON.parse(readFileSync(subPath, "utf8"));
  const id = Math.random().toString(36).slice(2, 8);
  const navigate = `${origin}/item/${id}`;
  badge += 1;
  let payload: object;
  if (kind === "declarative") {
    // Declarative Web Push (iOS 18.4+): shown by the browser without running the service worker.
    payload = {
      web_push: 8030,
      notification: { title: `Stead test ${id}`, body: `Declarative. Tap should open /item/${id}`, navigate, tag: `t-${id}` },
      app_badge: String(badge),
    };
  } else if (kind === "classic") {
    payload = { kind: "classic", title: `Stead test ${id}`, body: `Classic SW push. Tap should open /item/${id}`, url: navigate, tag: `t-${id}`, badge };
  } else if (kind === "withdraw") {
    // Declarative fallback so iOS never sees a silent push; the SW intercepts it,
    // closes every delivered notification, then shows a replacement saying how many it closed.
    payload = {
      web_push: 8030,
      notification: { title: "Stead withdraw test", body: "SW did NOT intercept (declarative fallback shown)", navigate: `${origin}/item/withdraw-${id}` },
      kind: "withdraw",
    };
  } else throw new Error(`unknown kind ${kind}`);

  log({ event: "scheduled", kind, id, delaySec, navigate });
  setTimeout(async () => {
    try {
      const res = await webpush.sendNotification(sub, JSON.stringify(payload), { TTL: 600, urgency: "high" });
      log({ event: "sent", kind, id, status: res.statusCode });
    } catch (e: any) {
      log({ event: "send-failed", kind, id, status: e.statusCode, body: e.body, message: e.message });
    }
  }, delaySec * 1000);
  return { id, navigate, delaySec };
}

Bun.serve({
  port: PORT,
  async fetch(req) {
    const url = new URL(req.url);
    // Behind tailscale serve / a proxy, trust the forwarded host for the navigate URL.
    const host = req.headers.get("x-forwarded-host") ?? url.host;
    const origin = `https://${host}`;
    const json = (o: unknown, status = 200) => Response.json(o, { status });

    if (url.pathname === "/api/vapid") return json({ publicKey: vapid.publicKey });
    if (url.pathname === "/api/subscribe" && req.method === "POST") {
      const sub = await req.json();
      writeFileSync(subPath, JSON.stringify(sub));
      log({ event: "subscribed", endpointHost: new URL(sub.endpoint).host });
      return json({ ok: true });
    }
    if (url.pathname === "/api/send" && req.method === "POST") {
      try {
        const kind = url.searchParams.get("kind") ?? "declarative";
        const delay = Math.min(Number(url.searchParams.get("delay") ?? 15), 600);
        return json(await send(origin, kind, delay));
      } catch (e: any) {
        return json({ error: e.message }, 400);
      }
    }
    if (url.pathname === "/api/log" && req.method === "POST") {
      log({ event: "client", ...(await req.json()) });
      return json({ ok: true });
    }
    if (url.pathname === "/api/results") return new Response(existsSync(logPath) ? readFileSync(logPath) : "", { headers: { "content-type": "text/plain" } });

    // Static files; any other path (e.g. /item/abc) gets the app shell so the tap target is visible.
    const file = Bun.file(join(PUBLIC, url.pathname.replace(/^\/+/, "")));
    if (!url.pathname.includes("..") && url.pathname !== "/" && (await file.exists())) {
      const headers: Record<string, string> = { "cache-control": "no-store" };
      if (url.pathname === "/sw.js") headers["service-worker-allowed"] = "/";
      return new Response(file, { headers });
    }
    return new Response(Bun.file(join(PUBLIC, "index.html")), { headers: { "content-type": "text/html", "cache-control": "no-store" } });
  },
});
console.log(`device test listening on :${PORT}`);
