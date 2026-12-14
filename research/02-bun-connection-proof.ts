/**
 * Throwaway Bun connection proof for ticket 02-client-runtime-on-bun.
 *
 * Proves that `@t3tools/client-runtime` runs natively on Bun against the running
 * local Environment, discovers `~/.t3/userdata/server-runtime.json`, pairs via
 * `t3 pair` through `ConnectionOnboarding.registerPairing`, connects over
 * WebSocket + Effect RPC, consumes `createEnvironmentShellAtoms` via
 * `AtomRegistry`, lists projects & threads, and revokes the created session(s).
 *
 * Security invariants:
 * - Never prints or persists any pairing URL, pairing token, or session token.
 * - Always revokes created sessions in `finally`.
 * - Never modifies server settings.
 */

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";

import * as Context from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Context.js";
import * as Digest from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/crypto/Digest.js";
import * as SecureRandom from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/crypto/SecureRandom.js";
import * as Effect from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Effect.js";
import * as Layer from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Layer.js";
import * as Option from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Option.js";
import * as Ref from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Ref.js";
import * as Stream from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/Stream.js";
import * as Socket from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/socket/Socket.js";
import {
  AsyncResult,
  Atom,
  AtomRegistry,
} from "/tmp/t3code-research/repo/packages/client-runtime/node_modules/effect/dist/reactivity/index.js";

import type { EnvironmentId } from "/tmp/t3code-research/repo/packages/contracts/src/index.ts";
import {
  Connection,
  ConnectionBlockedError,
  ConnectionOnboarding,
  Connectivity,
  CredentialStore,
  ProfileStore,
  Wakeups,
} from "/tmp/t3code-research/repo/packages/client-runtime/src/connection/index.ts";
import { TokenStore } from "/tmp/t3code-research/repo/packages/client-runtime/src/authorization/index.ts";
import {
  ClientCapabilities,
  ConnectionCatalogDocument,
  EMPTY_CONNECTION_CATALOG_DOCUMENT,
  Persistence,
  PlatformConnectionSource,
  forgetRemovedConnectionsInCatalog,
  putRemoteDpopTokenInCatalog,
  registerConnectionInCatalog,
  removeCatalogValue,
  removeConnectionFromCatalog,
  replaceCatalogValue,
  setConnectionEnabledInCatalog,
  setConnectionPinnedInCatalog,
  setRoutesInCatalog,
} from "/tmp/t3code-research/repo/packages/client-runtime/src/platform/index.ts";
import {
  DpopProof,
  ManagedRelay,
} from "/tmp/t3code-research/repo/packages/client-runtime/src/relay/index.ts";
import { layerRemoteHttpClient } from "/tmp/t3code-research/repo/packages/client-runtime/src/rpc/index.ts";
import { createEnvironmentCatalogAtoms } from "/tmp/t3code-research/repo/packages/client-runtime/src/state/connections.ts";
import {
  ShellSnapshotLoader,
  createEnvironmentShellAtoms,
  type EnvironmentShellState,
} from "/tmp/t3code-research/repo/packages/client-runtime/src/state/shell.ts";
import {
  createRuntimeCommand,
  runAtomCommand,
} from "/tmp/t3code-research/repo/packages/client-runtime/src/state/runtime.ts";

const PROOF_LABEL = "t3-tui-bun-proof";

type ProofMode = "dpop-global-ws" | "bearer-direct-headers";

async function runCli(args: string[]): Promise<string> {
  const proc = Bun.spawn(["t3", ...args], {
    stdout: "pipe",
    stderr: "pipe",
  });
  const [stdout, stderr, exitCode] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);
  if (exitCode !== 0) {
    throw new Error(`t3 ${args[0]} failed (exit ${exitCode}): ${stderr.trim()}`);
  }
  return stdout;
}

async function mintPairingUrl(label: string): Promise<string> {
  const stdout = await runCli(["pair", "--label", label, "--ttl", "2m"]);
  const line = stdout.split("\n").find((l) => l.startsWith("Pairing URL: "));
  if (!line) {
    throw new Error("Could not locate Pairing URL line in `t3 pair` output.");
  }
  return line.slice("Pairing URL: ".length).trim();
}

async function revokeProofPairingLinks(label: string): Promise<number> {
  const raw = await runCli(["auth", "pairing", "list", "--json"]);
  const links = JSON.parse(raw) as ReadonlyArray<{
    readonly id: string;
    readonly label?: string;
  }>;
  let revoked = 0;
  for (const link of links) {
    if (link.label === label) {
      await runCli(["auth", "pairing", "revoke", link.id]);
      revoked += 1;
    }
  }
  return revoked;
}

async function revokeProofSessions(label: string): Promise<number> {
  const raw = await runCli(["auth", "session", "list", "--json"]);
  const sessions = JSON.parse(raw) as ReadonlyArray<{
    readonly sessionId: string;
    readonly client?: { readonly label?: string };
  }>;
  let revoked = 0;
  for (const session of sessions) {
    if (session.client?.label === label) {
      await runCli(["auth", "session", "revoke", session.sessionId]);
      revoked += 1;
    }
  }
  return revoked;
}

function discoverLocalRuntimeState(): {
  readonly statePath: string;
  readonly pid: number;
  readonly origin: string;
  readonly serverVersion?: string;
} {
  const baseDir = process.env.T3CODE_HOME?.trim() || path.join(os.homedir(), ".t3");
  const statePath = path.join(baseDir, "userdata", "server-runtime.json");
  const parsed = JSON.parse(fs.readFileSync(statePath, "utf8")) as {
    pid: number;
    origin: string;
    serverVersion?: string;
  };
  // Signal 0 checks PID liveness.
  process.kill(parsed.pid, 0);
  return { statePath, ...parsed };
}

function makeInMemoryStorageLayer() {
  return Layer.effectContext(
    Effect.gen(function* () {
      const docRef = yield* Ref.make<ConnectionCatalogDocument>(EMPTY_CONNECTION_CATALOG_DOCUMENT);

      const update = (fn: (doc: ConnectionCatalogDocument) => ConnectionCatalogDocument) =>
        Ref.update(docRef, fn);

      const targetStore = Persistence.ConnectionTargetStore.of({
        list: Ref.get(docRef).pipe(Effect.map((d) => d.targets)),
        listDisabled: Ref.get(docRef).pipe(Effect.map((d) => d.disabledEnvironmentIds)),
        listRemoved: Ref.get(docRef).pipe(Effect.map((d) => d.removedEnvironmentIds ?? [])),
        listPinned: Ref.get(docRef).pipe(Effect.map((d) => d.pinnedEnvironmentIds)),
      });

      const registrationStore = Persistence.ConnectionRegistrationStore.of({
        register: (registration, routes) =>
          update((d) => registerConnectionInCatalog(d, registration, routes)),
        setRoutes: (environmentId, routes) =>
          update((d) => setRoutesInCatalog(d, environmentId, routes)),
        remove: (environmentId, options) =>
          update((d) => removeConnectionFromCatalog(d, environmentId, options)),
        setEnabled: (environmentId, enabled) =>
          update((d) => setConnectionEnabledInCatalog(d, environmentId, enabled)),
        forgetRemoved: update(forgetRemovedConnectionsInCatalog),
        setPinned: (environmentId, pinned) =>
          update((d) => setConnectionPinnedInCatalog(d, environmentId, pinned)),
      });

      const profileStore = ProfileStore.make({
        get: (connectionId) =>
          Ref.get(docRef).pipe(
            Effect.map((d) =>
              Option.fromUndefinedOr(d.profiles.find((p) => p.connectionId === connectionId)),
            ),
          ),
        put: (profile) =>
          update((d) => ({
            ...d,
            profiles: replaceCatalogValue(d.profiles, (v) => v.connectionId, profile),
          })),
        remove: (connectionId) =>
          update((d) => ({
            ...d,
            profiles: removeCatalogValue(d.profiles, (v) => v.connectionId, connectionId),
          })),
      });

      const credentialStore = CredentialStore.make({
        get: (connectionId) =>
          Ref.get(docRef).pipe(
            Effect.map((d) =>
              Option.fromUndefinedOr(
                d.credentials.find((c) => c.connectionId === connectionId)?.credential,
              ),
            ),
          ),
        put: (connectionId, credential) =>
          update((d) => ({
            ...d,
            credentials: replaceCatalogValue(d.credentials, (v) => v.connectionId, {
              connectionId,
              credential,
            }),
          })),
        remove: (connectionId) =>
          update((d) => ({
            ...d,
            credentials: removeCatalogValue(d.credentials, (v) => v.connectionId, connectionId),
          })),
      });

      const remoteTokenStore = TokenStore.make({
        get: (environmentId) =>
          Ref.get(docRef).pipe(
            Effect.map((d) =>
              Option.fromUndefinedOr(
                d.remoteDpopTokens.find((t) => t.environmentId === environmentId),
              ),
            ),
          ),
        put: (token) => update((d) => putRemoteDpopTokenInCatalog(d, token)),
        remove: (environmentId) =>
          update((d) => ({
            ...d,
            remoteDpopTokens: removeCatalogValue(
              d.remoteDpopTokens,
              (v) => v.environmentId,
              environmentId,
            ),
          })),
      });

      const cacheStore = Persistence.EnvironmentCacheStore.of({
        loadShell: () => Effect.succeedNone,
        saveShell: () => Effect.void,
        loadThread: () => Effect.succeedNone,
        saveThread: () => Effect.void,
        removeThread: () => Effect.void,
        loadServerConfig: () => Effect.succeedNone,
        saveServerConfig: () => Effect.void,
        loadVcsRefs: () => Effect.succeedNone,
        saveVcsRefs: () => Effect.void,
        removeVcsRefs: () => Effect.void,
        clearVcsRefs: () => Effect.void,
        clear: () => Effect.void,
      });

      return Context.make(Persistence.ConnectionTargetStore, targetStore).pipe(
        Context.add(Persistence.ConnectionRegistrationStore, registrationStore),
        Context.add(ProfileStore.ConnectionProfileStore, profileStore),
        Context.add(CredentialStore.ConnectionCredentialStore, credentialStore),
        Context.add(TokenStore.RemoteDpopAccessTokenStore, remoteTokenStore),
        Context.add(Persistence.EnvironmentCacheStore, cacheStore),
      );
    }),
  );
}

function makeBunDpopSignerLayer(enabled: boolean) {
  if (!enabled) {
    // Failing signer forces ConnectionOnboarding to fall back to BearerConnectionCredential.
    return Layer.succeed(
      ManagedRelay.ManagedRelayDpopSigner,
      ManagedRelay.ManagedRelayDpopSigner.of({
        thumbprint: Effect.fail(
          new ManagedRelay.ManagedRelayDpopKeyLoadError({
            keyStore: "indexed-db",
            cause: "disabled for bearer-direct-headers proof",
          }),
        ),
        createProof: (input) =>
          Effect.fail(
            new ManagedRelay.ManagedRelayDpopProofCreationError({
              method: input.method,
              url: input.url,
              cause: "disabled for bearer-direct-headers proof",
            }),
          ),
      }),
    );
  }

  return DpopProof.layerSigner({
    keyStore: "indexed-db",
    loadOrCreateKey: Effect.tryPromise({
      try: async () => {
        const pair = (await crypto.subtle.generateKey(
          { name: "ECDSA", namedCurve: "P-256" },
          true,
          ["sign", "verify"],
        )) as CryptoKeyPair;
        const jwk = await crypto.subtle.exportKey("jwk", pair.publicKey);
        if (jwk.kty !== "EC" || jwk.crv !== "P-256" || !jwk.x || !jwk.y) {
          throw new Error("Unexpected exported public JWK");
        }
        return {
          publicJwk: { kty: "EC" as const, crv: "P-256" as const, x: jwk.x, y: jwk.y },
          sign: (signingInput: Uint8Array) =>
            Effect.tryPromise({
              try: async () => {
                const sig = await crypto.subtle.sign(
                  { name: "ECDSA", hash: "SHA-256" },
                  pair.privateKey,
                  signingInput,
                );
                return new Uint8Array(sig);
              },
              catch: (cause) =>
                new DpopProof.DpopProofError({ message: "WebCrypto ECDSA sign failed", cause }),
            }),
        };
      },
      catch: (cause) =>
        new DpopProof.DpopProofError({ message: "WebCrypto P-256 keygen failed", cause }),
    }),
  }).pipe(Layer.provide(Layer.mergeAll(Digest.layerWebCrypto, SecureRandom.layerWebCrypto)));
}

/** Bun WebSocket constructor that forwards `{ headers, protocols }` natively. */
const layerBunWebSocketConstructor = Layer.succeed(
  Socket.WebSocketConstructor,
  (url, options) => {
    if (options === undefined) {
      return new globalThis.WebSocket(url);
    }
    if (typeof options === "string" || Array.isArray(options)) {
      return new globalThis.WebSocket(url, options);
    }
    return new (globalThis.WebSocket as unknown as new (
      url: string,
      options: { readonly protocols?: string | ReadonlyArray<string>; readonly headers?: Record<string, string> },
    ) => WebSocket)(url, {
      ...(options.protocols !== undefined ? { protocols: options.protocols } : {}),
      ...(options.headers !== undefined ? { headers: options.headers } : {}),
    });
  },
);

function makeBunCapabilitiesLayer() {
  const unsupportedSsh = () =>
    Effect.fail(
      new ConnectionBlockedError({
        reason: "unsupported",
        detail: "SSH environments are not enabled in t3-tui v1.",
      }),
    );

  return Layer.succeedContext(
    Context.make(
      ClientCapabilities.CloudSession,
      ClientCapabilities.CloudSession.of({
        identity: Effect.succeedNone,
        clerkToken: Effect.fail(
          new ConnectionBlockedError({
            reason: "authentication",
            detail: "T3 Connect is not enabled in t3-tui v1.",
          }),
        ),
      }),
    ).pipe(
      Context.add(
        ClientCapabilities.RelayDeviceIdentity,
        ClientCapabilities.RelayDeviceIdentity.of({ deviceId: Effect.succeedNone }),
      ),
      Context.add(
        ClientCapabilities.PrimaryEnvironmentAuth,
        ClientCapabilities.PrimaryEnvironmentAuth.of({ bearerToken: Effect.succeedNone }),
      ),
      Context.add(
        ClientCapabilities.ClientPresentation,
        ClientCapabilities.ClientPresentation.of({
          metadata: {
            label: PROOF_LABEL,
            deviceType: "desktop",
            os: process.platform,
            appVersion: "0.0.0-proof",
          },
        }),
      ),
      Context.add(
        ClientCapabilities.SshEnvironmentGateway,
        ClientCapabilities.SshEnvironmentGateway.of({
          provision: unsupportedSsh,
          prepare: unsupportedSsh,
          disconnect: () => Effect.void,
        }),
      ),
    ),
  );
}

async function runMode(mode: ProofMode, pairingUrl: string): Promise<void> {
  const useDpop = mode === "dpop-global-ws";
  const layerHttp = layerRemoteHttpClient((input, init) => globalThis.fetch(input, init));
  const layerDpop = makeBunDpopSignerLayer(useDpop);
  const layerRelay = ManagedRelay.layer({
    relayUrl: "http://relay.invalid",
    clientId: "t3code-desktop",
  }).pipe(Layer.provide(Layer.mergeAll(layerHttp, layerDpop)));

  const layerBase = Layer.mergeAll(
    layerHttp,
    layerDpop,
    layerRelay,
    useDpop ? Socket.layerWebSocketConstructorGlobal : layerBunWebSocketConstructor,
    makeInMemoryStorageLayer(),
    makeBunCapabilitiesLayer(),
    Connectivity.layer({ status: Effect.succeed("online"), changes: Stream.empty }),
    Wakeups.layer({ changes: Stream.empty }),
    Layer.succeed(
      PlatformConnectionSource.PlatformConnectionSource,
      PlatformConnectionSource.PlatformConnectionSource.of({ registrations: Stream.empty }),
    ),
  );

  const layerApp = ShellSnapshotLoader.layer.pipe(
    Layer.provideMerge(
      Connection.layerWithOptions({
        directWebSocketHeaders: !useDpop,
        omitKeybindings: true,
        sparseSettings: true,
        providerCatalogsOnDemand: true,
        providerCatalogDigests: true,
        providerStatusDeltas: true,
        modelCapabilityProfiles: true,
        pingInterval: "10 seconds",
      }),
    ),
    Layer.provideMerge(layerBase),
  );

  const atomRuntime = Atom.runtime(layerApp);
  const registry = AtomRegistry.make();
  const catalogAtoms = createEnvironmentCatalogAtoms(atomRuntime);
  const shellAtoms = createEnvironmentShellAtoms(atomRuntime);

  let unsubscribeShell: (() => void) | undefined;
  let unsubscribeConn: (() => void) | undefined;

  const registerPairingCommand = createRuntimeCommand(atomRuntime, {
    label: "proof:register-pairing",
    execute: (url: string) =>
      ConnectionOnboarding.ConnectionOnboarding.pipe(
        Effect.flatMap((onboarding) => onboarding.registerPairing({ pairingUrl: url })),
      ),
  });

  try {
    // Pair via ConnectionOnboarding.registerPairing (same path web/mobile use).
    const pairingResult = await runAtomCommand(registry, registerPairingCommand, pairingUrl);
    if (pairingResult._tag !== "Success") {
      throw new Error(`registerPairing failed in mode=${mode}: ${String(pairingResult.cause)}`);
    }
    const environmentId: EnvironmentId = pairingResult.value;

    const connPhases: string[] = [];
    unsubscribeConn = registry.subscribe(
      catalogAtoms.stateAtom(environmentId),
      (res) => {
        if (AsyncResult.isSuccess(res)) {
          connPhases.push(res.value.phase);
        }
      },
      { immediate: true },
    );

    const liveShell = await new Promise<EnvironmentShellState>((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new Error(`Timed out waiting for live shell in mode=${mode}; phases=${connPhases.join("->")}`));
      }, 15_000);

      unsubscribeShell = registry.subscribe(
        shellAtoms.stateValueAtom(environmentId),
        (state) => {
          if (state.status === "live" && Option.isSome(state.snapshot)) {
            clearTimeout(timer);
            resolve(state);
          } else if (Option.isSome(state.error)) {
            clearTimeout(timer);
            reject(new Error(`Shell error in mode=${mode}: ${state.error.value}`));
          }
        },
        { immediate: true },
      );
    });

    const snapshot = Option.getOrThrow(liveShell.snapshot);
    console.log(
      JSON.stringify(
        {
          mode,
          environmentId,
          connectionPhases: connPhases,
          shellStatus: liveShell.status,
          snapshotSequence: snapshot.snapshotSequence,
          projectCount: snapshot.projects.length,
          threadCount: snapshot.threads.length,
          sampleProjects: snapshot.projects.slice(0, 3).map((p) => p.title),
          sampleThreads: snapshot.threads.slice(0, 5).map((t) => ({
            id: t.id,
            title: t.title,
            branch: t.branch,
          })),
        },
        null,
        2,
      ),
    );
  } finally {
    unsubscribeShell?.();
    unsubscribeConn?.();
    registry.dispose();
  }
}

async function main() {
  const local = discoverLocalRuntimeState();
  console.log(
    `Discovered local Environment via ${local.statePath}: pid=${local.pid}, origin=${local.origin}, version=${local.serverVersion ?? "unknown"}`,
  );

  try {
    for (const mode of ["dpop-global-ws", "bearer-direct-headers"] as const) {
      const pairingUrl = await mintPairingUrl(PROOF_LABEL);
      await runMode(mode, pairingUrl);
    }
  } finally {
    const [revokedSessions, revokedLinks] = await Promise.all([
      revokeProofSessions(PROOF_LABEL),
      revokeProofPairingLinks(PROOF_LABEL),
    ]);
    console.log(
      `Cleanup: revoked ${revokedSessions} temporary session(s) and ${revokedLinks} unconsumed pairing link(s) for '${PROOF_LABEL}'.`,
    );
  }
}

await main();
