# Device test: Home Screen web app on iPhone and Apple Watch

Throwaway harness for [Test the Home Screen web app on the owner's iPhone and Watch](https://github.com/soodoh/stead/issues/62). Never merged. Not Stead code.

## Run

On any tailnet machine with Bun:

```sh
bun install
bun server.ts                  # listens on :8062
tailscale serve --bg 8062      # https://<machine>.<tailnet>.ts.net/
```

Results are appended to `.data/results.jsonl` (also `GET /api/results`). Turn off with `tailscale serve --https=443 off`.

## On the iPhone (iOS 18.4+)

1. Open the `https://…ts.net/` URL in Safari → Share → **Add to Home Screen** → open it from the Home Screen. `standalone` must read `true`.
2. **Enable notifications + subscribe** → Allow.
3. **Watch mirroring:** Send declarative push (20 s), lock the phone, Watch on wrist. Does it show on the Watch? Repeat with **classic**.
4. **Tap target:** tap a notification from the lock screen; the green box must read `Opened item: <same id>`. Repeat from the Watch (if it shows there) and from Notification Center with the app killed.
5. **Key persistence:** Generate + store key → swipe the app away → reopen → Load key + sign. Expect `ok: true`, `privateExtractable: false`; note `persisted`.
6. **Withdrawal:** send two declarative pushes, leave them delivered, then Send withdraw push. Did the two disappear from Notification Center? What do `before`/`after` say?

Record iOS and watchOS versions (Settings → General → About; Watch app → General → About).
