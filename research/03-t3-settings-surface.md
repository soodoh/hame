# 03 — T3 Code: the complete settings surface (facts for the Rust pivot)

Source: T3 Code **v0.1.16** clone at `/tmp/t3code-research/repo` (paths below are relative to it unless absolute), plus the installed `t3` binary (`t3 v0.1.16`, `/home/dev/.local/share/mise/installs/npm-t3/0.1.16/node_modules/.bin/t3`). Every `--help` page was captured read-only. `t3 policy settings` was also run, because it prints the manageable `settings.json` paths with their compiled defaults and changes nothing. Key names were read from the live `~/.t3/userdata/*.json` files; no values were recorded.

Prior research was used and not redone: `origin/research/gui-feature-inventory:research/04-gui-feature-inventory.md` covers the 24 settings sections and the feature-to-RPC map.

Conventions: `S:` means `packages/contracts/src/settings.ts`. "GUI page" is the web/desktop route `/settings/<page>` (list at `apps/web/src/components/settings/settingsSearch.ts:20-44`). Where no settings page edits a key, the table says **file-only** or names the non-settings UI that edits it. **UNVERIFIED** marks anything not confirmed in source.

---

## 0. Category summary (counts)

| # | Category | Count | Where stored | Who edits | Reload | Meaningless without T3 Connect? |
|---|---|---|---|---|---|---|
| A | Server settings (`settings.json`, `ServerSettings`) | **99** top-level keys (`S:1454-1732`); **117** dot-paths listed by `t3 policy settings` (corrected from 112 by re-running the installed v0.1.16 CLI on 2026-12-14; they cover 93 of the 99 top-level keys, all except `compactIdleThreads`, `observability`, `projectSettingsOverrides` and the 3 legacy `project*Overrides` maps) | `<T3 home>/userdata/settings.json` (`apps/server/src/config.ts:166`) | GUI (settings pages, per environment, optionally per project), file, some CLI (`t3 environment name`, `t3 theme`), agents through T3 MCP tools | **Hot**: the file is watched (`apps/server/src/serverSettings.ts:1614-1650`; `docs/user/tools.md:7` "reads the file as soon as it's saved"). Exceptions: `observability` needs a server restart (`docs/user/telemetry.md:36`). Agent sessions pick up MCP changes when they next start (`docs/user/tools.md:8`). | 2 keys fully (`requireConnectDeviceApproval`, `guestSharingEnabled`); see §24 |
| A′ | Server settings patch operations (`ServerSettingsPatch`) | 4 extra ops (`setModelFavorites`, `setModelsHidden`, `setProviderModelOrder`, `migrateModelPreferences`) | n/a (they mutate `favorites` / `providerModelPreferences`) | GUI model picker / Providers → Models | Hot | No |
| B | Project overrides (`projectSettingsOverrides[projectId]`) | **29** overridable keys + `providerInstances[id].enabled` (`S:1249-1323`) | inside `settings.json` | GUI (scope selector = project) | Hot | No |
| C | Project record fields (DB, `project.update`) | 11 editable fields (`packages/contracts/src/project.ts:209-239`) | `userdata/statev2.sqlite` (`config.ts:157`) | GUI Settings → Projects, CLI `t3 project add/rename/remove` | Hot (orchestration event) | No |
| D | `t3.json` (checked into repo) | 8 top-level keys + 9 per-script keys (`packages/contracts/src/t3ProjectFile.ts:26-155`) | `<repo root>/t3.json` | file only (GUI can import scripts) | Read from the branch or checkout (UNVERIFIED whether the root file is watched) | No |
| E | Provider instance config | envelope: 7 fields (`packages/contracts/src/providerInstance.ts:79-87`); 10 built-in drivers with 1-7 driver fields each (§7) | `settings.json` → `providerInstances`; secrets in `userdata/secrets/` | GUI Settings → Providers; file | Hot (registry rehydrates); open Claude threads need a restart for some flags (`S:1591`) | No |
| F | Model preferences | `favorites`, `providerModelPreferences.{hiddenModels,modelOrder}`, `customModels` per instance | Server copy (`S:1456-1459`) **and** client copy (`S:544-547`); custom models in `providerInstances.<id>.config.customModels` | Model picker, Providers → Models | Hot | No |
| G | Text generators | per entry: `kind,label,baseUrl,apiKey,enabled` (`S:1036-1042`) | `settings.json` → `textGenerators`; key in secret store | Settings → Providers → Text generators | Hot | No |
| H | Usage-limit sources & usage pricing | per source: `kind,label,url,managementKey,enabled` (`S:1002-1011`); 4 usage keys | `settings.json` | Settings → Providers → Usage providers; Usage page (prices and aliases); file-only (`usageModelFilter`, `usageHistoryRetentionDays`) | Hot | No |
| I | Secrets & secret providers | `secretProviders` (kind `one_password`, `config.account`); secret-valued fields (§10) | `settings.json` (references); `userdata/secrets/*.bin` (literal values) | Settings → Secrets (behind the `secret_providers` feature flag), any credential field's source picker | Hot. 1Password service-account and Connect env vars need a restart. | No |
| J | MCP servers & skills | `mcpServers`, `disabledSkills`, `disabledAgentMcpServers`, `dismissedMcpSignIns`, `mcpGatewayEnabled` + project and thread overrides | `settings.json`; sensitive values in the secret store | Settings → Tools; file; agents (`t3_mcp_server_update`) | Hot; sessions update on next start | No |
| K | Client settings (`ClientSettingsSchema`) | **93** keys (`S:433-654`) | Desktop: `<stateDir>/client-settings.json` (`apps/desktop/src/app/DesktopEnvironment.ts:203`); web: `localStorage["t3code:client-settings:v1"]` (`apps/web/src/clientPersistenceStorage.ts:5`) | GUI only (per device) | Immediate (local) | `loadBalancing*` relates to multi-environment use, not to Connect |
| L | Other per-device UI state (`localStorage`) | ~72 `t3code:*` keys, of which ~8 are real preferences (theme, custom themes, typography toggle, hidden nav entries, usage-page prefs) | browser `localStorage` | GUI | Immediate | No |
| M | Desktop app settings | 14 fields (`apps/desktop/src/settings/DesktopAppSettings.ts:106-120`) | `<stateDir>/desktop-settings.json` (`DesktopEnvironment.ts:202`); saved environments in `saved-environments.json` (`:204`) | Desktop GUI (Settings → Sharing & access, Connections, About) | Exposure changes restart the desktop backend (`docs/user/remote-access.md:39`) | Not desktop-only in principle; Electron-specific |
| N | Keybindings | 94 static command ids + `script.<id>.run`; 96 default rules; 17 when-context identifiers | `<T3 home>/userdata/keybindings.json` (`config.ts:165`) | GUI Settings → Keybindings (`server.upsertKeybinding` / `server.removeKeybinding`, `packages/contracts/src/rpc.ts:635-636`); file | **Hot** (watched, `apps/server/src/keybindings.ts:602-690`) | No |
| O | Themes | server: `defaultTheme`, `defaultAppearance` (+ `*SetAt`); published theme files; client theme state | `userdata/themes/<id>.json` (+ image); client `localStorage` | `t3 theme set/clear/show`, agents, GUI Appearance | Hot (themes dir watched, `apps/server/src/environmentTheme.ts:353-380`) | No |
| P | Workflows | `workflowsEnabled`, `workflowSkippedRunsKept`; definition files; KV store | `<T3 home>/workflows/*.ts` (`config.ts:170`) or `T3CODE_WORKFLOWS`; run state in DB | GUI Labs + Workflows page; `t3 workflow *`; file | **Hot** (folder watched, `docs/user/workflows.md:13`; `apps/server/src/workflows/WorkflowRuntime.ts:44-47`) | Webhook delivery while offline relies on Connect |
| Q | Managed policy | `schemaVersion, organization, supportUrl, settings{path:{value,locked}}, limits{11 keys}` (`packages/contracts/src/managedPolicy.ts:13-139`) | `/etc/t3code/policy.json` (Linux), macOS profile or file, Windows GPO/registry or file (`docs/user/managed-policy.md:36-42`) | Admin file; `t3 policy show/check/settings/templates` (read and validate only) | **Restart only** (`docs/user/managed-policy.md:10`) | `limits.connect` only |
| R | `T3CODE_*` environment variables (runtime, user-facing) | ~45 runtime vars (§19); about 150 distinct names in the repo, most of them build, dev or test | process env; `<T3 home>/service.env` for the background service | shell, `service.env`, `t3 up --lan` writes `T3CODE_LAN` | **Restart** | Relay and Clerk vars are Connect-only |
| S | Feature flags | 3 (`secret_providers`, `tanstack_source`, `github_app_client_id=`) (`packages/shared/src/FeatureFlags.ts:15-20`) | `T3CODE_FEATURE_FLAGS` | env only | Restart (`FeatureFlags.ts:11`) | No |
| T | `t3` CLI | 22 top-level subcommands, ~70 leaf commands (§22) | n/a | CLI | n/a | `t3 connect *`, `t3 auth connect-device *`, `t3 up --connect`, `t3 pair` relay scopes |
| U | Source-control hosts / issue trackers / device hosts | `sourceControlHosts` per driver; issue-tracker accounts in DB; 3 device-host kinds | `settings.json`; `statev2.sqlite` (`issue_tracker_accounts`, `issue_tracker_bindings`: `apps/server/src/persistence/Migrations/109_IssueTrackerAccounts.ts:10`) | Settings → Source control, Devices | Hot | No |
| V | Linked environments & saved environments | peer links (server); saved environment catalog (client) | server DB table `peer_environment_links` (`apps/server/src/persistence/Migrations/070_PeerLinks.ts`; verified); desktop `saved-environments.json`, web `localStorage` | `t3 environment link/list/unlink`, Settings → Environments | Hot | No (links work over LAN, Tailscale or loopback: `t3 environment link --help`) |

---

## 1. Storage map (one T3 home, default `~/.t3`)

Derived from `apps/server/src/config.ts:153-182` and confirmed against `ls ~/.t3 ~/.t3/userdata`.

| Path | Contents | Edited by |
|---|---|---|
| `~/.t3/userdata/settings.json` | Sparse `ServerSettings`: only non-default keys are written (`S:1847-1907`) | server (GUI/CLI/agents), hand edits |
| `~/.t3/userdata/keybindings.json` | `KeybindingRule[]` (max 256, `packages/contracts/src/keybindings.ts:8,157`) | server, hand edits |
| `~/.t3/userdata/keybindings-migrations/` | default-binding migration markers (dir exists on host) | server |
| `~/.t3/userdata/client-settings.json` | `ClientSettings` (desktop app, or the desktop-hosted local environment) | desktop |
| `~/.t3/userdata/desktop-settings.json`, `saved-environments.json` | desktop app settings, saved environment catalog (`DesktopEnvironment.ts:202-204`) | desktop |
| `~/.t3/userdata/themes/` | published environment themes `<id>.json` (+ `<id>.jpg/png/webp`) (`docs/user/appearance.md:64,85`) | `t3 theme set <file>`, agents, hand edits |
| `~/.t3/userdata/secrets/` | secret store (`*.bin`; settings secrets, MCP secret values, keys) (`config.ts:182`) | server only |
| `~/.t3/userdata/statev2.sqlite` | orchestration DB: projects, threads, scheduled tasks, issue-tracker accounts, auth sessions, etc. | server |
| `~/.t3/userdata/server-runtime.json`, `environment-id`, `anonymous-id` | runtime identity/state | server |
| `~/.t3/userdata/logs/` (`server.trace.ndjson`, `provider/`, `terminals/`) | logs | server |
| `~/.t3/workflows/` | workflow definition `.ts` files (`config.ts:170`) | user/agent |
| `~/.t3/worktrees/` | default worktree root (`config.ts:169`) | server |
| `~/.t3/caches/` | provider status cache, worktree checkout cache | server |
| `~/.t3/service.env` | `KEY=VALUE` env for the background service (`docs/user/background-service.md:28-38`) | `t3 up`, hand edits |
| `/etc/t3code/policy.json` (Linux) | managed policy | admin |

`--base-dir` / `T3CODE_HOME` relocate the whole tree. A dev URL without an explicit base dir uses `dev/` instead of `userdata/` (`config.ts:153-156`).

---

## 2. Server settings — `settings.json` (`ServerSettings`, `S:1454-1732`), 99 keys

Legend: **P** = project-overridable (`PROJECT_SCOPED_SERVER_SETTING_KEYS`, `S:1249-1279`). **Pol** = manageable by policy (appears in `t3 policy settings`). **Scope** = auth scope a client needs to patch it (`S:2411-2456`): default `settings:write`; `providers:manage` for `providerInstances/usageLimitSources/textGenerators/secretProviders/mcpServers` and for any secret reference; `access:write` for `requireConnectDeviceApproval` and `enablePreviewTunnel`; `orchestration:operate` in addition whenever a patch carries project scripts.

`defaultTheme`, `defaultThemeSetAt`, `defaultAppearance` and `defaultAppearanceSetAt` are **excluded from client patches**; only the theme service (`t3 theme`) sets them (`S:2395-2398`).

### 2.1 Threads, models & runtime

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `defaultModelSelection` (`S:1523`) | `ModelSelection \| null` `{instanceId, model, options[{id,value}]}` | `null` | Model for new threads | threads ("Default model") | ✓ | ✓ |
| `fallbackModelSelection` (`S:1526`) | `ModelSelection \| null` | `null` | Model used when the default is unavailable | threads | – | ✓ |
| `defaultRuntimeMode` (`S:1529`) | `"approval-required"\|"auto-accept-edits"\|"auto"\|"full-access"` (`providerPolicy.ts:25-32`) | `"full-access"` | Permission mode for new threads | threads ("Permissions") | ✓ | ✓ |
| `defaultThreadEnvMode` (`S:1643`) | `"local"\|"worktree"` or null/omitted | omitted. Inherits `t3.json`, then `"local"` (`t3ProjectFile.ts:159-162`) | Where new threads start | threads ("New threads") | ✓ | ✓ |
| `responseStreamingMode` (`S:1472`) | `"turn"\|"paragraph"` | `"paragraph"` | Streaming granularity | threads | ✓ | ✓ |
| `textGenerationModelSelection` (`S:1654`) | `ModelSelection` | `{instanceId:"codex", model:"gpt-6-luna", options:[{id:"reasoningEffort",value:"low"}]}` (`model.ts:149-152`) | Model for titles, commit messages and similar | threads ("Text generation model") | ✓ | ✓ |
| `threadTitleInstructions` (`S:1668`) | string | `""` | Extra title-generation prompt | threads | ✓ | ✓ |
| `promptSuggestionsEnabled` (`S:1592`) | bool | `true` (wire default false for old servers, `S:1741-1744`) | Predicted next prompt (Claude/Codex) | threads ("Suggest next prompt") | – | ✓ |
| `compactIdleThreads` (`S:1557`) | bool \| mode (legacy) | `false` | Legacy idle-compaction switch, kept for shipped clients (`S:829-831`) | providers (via `idleCompaction`) | – | ✗ (manage `idleCompaction`) |
| `idleCompaction` (`S:1560`) | `"onReturn"\|"beforeCacheExpires"\|"off"` (optional) | absent → derived from `compactIdleThreads` (`S:2069-2075`) | When to compact idle threads over 200k tokens | providers ("Compact idle threads") | – | ✓ |
| `backgroundCompactionEnabled` (`S:1594`) | bool | `false` | Beta side-of-turn compaction | labs | – | ✓ |
| `continueThreadsAfterServerUpdate` (`S:1479`) | bool | `true` | Resume running threads after restart | maintenance | ✓ | ✓ |
| `agentFeedback.mode` (`S:1475`) | `"off"\|"on-request"\|"auto"` | `"off"` | Agents report T3 feedback (`t3 feedback` needs `auto`) | labs | – | ✓ |

### 2.2 Sidebar, thread lifecycle & snooze (server-side parts)

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `sidebarAutoSettleAfterDays` (`S:1554`) | int 1-90 \| null | `7` | Auto-settle inactive threads | threads | ✓ | ✓ |
| `sidebarAutoSettleOnMerge` (`S:1610`) | bool | `true` | Settle on PR merge | threads | ✓ | ✓ |
| `sidebarAutoSettleKeepPullRequests` (`S:1607`) | bool | `false` | Keep threads that have a PR | threads | ✓ | ✓ |
| `snoozeLimitedThreads` (`S:1561`) | bool | `false` | Snooze until usage limits reset | threads | – | ✓ |
| `autoResumeLimitedThreads` (`S:1562`) | bool | `false` | Resume after limit reset | threads | – | ✓ |
| `snoozePresets` (`S:1563`) | ≤8 × `{kind:"after",minutes}` \| `{kind:"at",day,time:"HH:MM"}` (`S:133-154`) | 5 presets: 60m, 180m, today 18:00, tomorrow 09:00, monday 09:00 | Snooze menu options | threads ("Snooze options") | – | ✓ |
| `hiddenThreadTags` (`S:1567`) | string[] | `[]` | Tags hidden while `hideTaggedThreads` is on | **file-only** (no settings editor found in `apps/web/src`) | – | ✓ |
| `hideTaggedThreads` (`S:1577`) | bool | `false` | Hide tagged threads on all clients | **file-only** (UNVERIFIED: may be toggled from the sidebar) | – | ✓ |
| `threadGroupsEnabled` (`S:1584`) | bool | `false` | Beta thread groups | labs | – | ✓ |
| `guestSharingEnabled` (`S:1579`) | bool | `false` | Beta guest links (**need T3 Connect**, `docs/user/guest-links.md:8`) | labs | – | ✓ |

### 2.3 Worktrees, git & source control

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `worktreesDirectory` (`S:1465`) | string (abs path) | `""` → `~/.t3/worktrees` | Worktree location | worktrees | – | ✓ |
| `previousWorktreesDirectories` (`S:1469`) | string[] | `[]` | Server-maintained history (not user-edited) | – (internal) | – | ✓ (listed) |
| `fastWorktreeCheckout` (`S:1467`) | bool | `false` | macOS APFS clone (Labs beta) | labs | – | ✓ |
| `newWorktreesStartFromOrigin` (`S:1644`) | bool | `true` | Base new worktrees on the remote | worktrees | ✓ | ✓ |
| `worktreeSubmodules` (`S:1648`) | `"recursive"\|"top-level"\|"none"` \| null | `null` → inherits `t3.json`, then `"recursive"` | Submodule population | worktrees | ✓ | ✓ |
| `worktreeCleanup` (`S:1460`) | `null \| {mode:"off"} \| {mode:"custom", rules:{worktreeKeepWhen, worktreeAfterDays, worktreeSettledAfterDays, worktreeOnMerge, worktreeOnDelete, worktreeUnchanged}}` (`S:1227-1247`) | `null` | Project-level cleanup override shape | worktrees ("Worktree cleanup") | ✓ | ✓ |
| `storageCleanup.worktreeKeepWhen` (`S:1416`) | `"any-local-files"\|"uncommitted-changes"\|"tracked-changes"` | `"uncommitted-changes"` | Keep rule | worktrees | (via `worktreeCleanup`) | ✓ |
| `storageCleanup.worktreeAfterDays` | int 1-3650 \| null | `null` | Age-based cleanup | worktrees | – | ✓ |
| `storageCleanup.worktreeSettledAfterDays` | int 0-3650 \| null | `null` | Cleanup after settle | worktrees | – | ✓ |
| `storageCleanup.worktreeOnMerge` / `worktreeOnDelete` / `worktreeUnchanged` | bool | `false` each | Event-based cleanup | worktrees | – | ✓ |
| `storageCleanup.browserArtifactsAfterDays` / `logsAfterDays` | int 1-3650 \| null | `null` | Artifact and log retention | maintenance ("Artifacts and logs") | – | ✓ |
| `branchNamingMode` (`S:1669`) | `"static"\|"semantic"\|"custom"` | `"static"` | Worktree branch naming | worktrees | ✓ | ✓ |
| `branchNamePrefix` (`S:1672`) | string | `"t3"` | Static prefix | worktrees | ✓ | ✓ |
| `branchNameInstructions` (`S:1673`) | string | `""` | Custom naming prompt | worktrees | ✓ | ✓ |
| `defaultAutoPull` (`S:1513`) | bool | `false` | Fast-forward the default branch automatically | source-control ("Automatically pull") | ✓ | ✓ |
| `automaticGitFetchInterval` (`S:1613`) | ms (Duration) | `30000` | Background fetch | maintenance ("Git fetch interval") | – | ✓ |
| `removeAgentCreditsOnMerge` (`S:1674`) | bool | `false` | Strip co-author trailers | source-control | ✓ | ✓ |
| `pullRequestMergeMethod` (`S:1687`) | `"merge"\|"squash"\|"rebase"\|"fast-forward"` \| null | `null` | Default merge method | source-control | ✓ | ✓ |
| `sourceControlWritingStyle.mode` (`S:1124-1132`) | `"repo_conventions"\|"conventional_commits"\|"custom"` | `"repo_conventions"` | Commit/PR writing style. Legacy string form accepted (`S:1135-1154`) | source-control | ✓ | ✓ |
| `sourceControlWritingStyle.customInstructions` | string | `""` | – | source-control | ✓ | ✓ |
| `sourceControlWritingStyle.followChangeRequestTemplates` | bool | `true` | Follow PR templates | source-control | ✓ | ✓ |
| `sourceControlWriterModelSelection` (`S:1678`) | `ModelSelection \| null` | `null` | Model for commits/PRs | source-control | ✓ | ✓ |
| `reviewGuidesEnabled` (`S:1681`) | bool | `false` | Review guides (beta) | source-control | – | ✓ |
| `reviewGuideModelSelection` (`S:1682`) | `ModelSelection \| null` | `null` | – | source-control | ✓ | ✓ |
| `reviewGuideInstructions` (`S:1685`) | string | `""` | – | source-control | ✓ | ✓ |
| `sourceControlHosts` (`S:1696`) | `Record<driverKind, Record<string,unknown>>`, decoded per driver (§23) | `{}` | Host accounts and tokens | source-control | – | ✓ |
| `offeredSourceControlProviders` (`S:1700`) | `Record<kind,bool>` | `{}` | Hosts offered in add/publish pickers | source-control | – | ✓ |

### 2.4 Projects defaults

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `defaultProjectScripts` (`S:1514`) | `ProjectScript[]` (`project.ts:36-47`) | `[]` | Scripts/actions applied to projects | projects ("Actions") | ✓ | ✓ |
| `addProjectBaseDirectory` (`S:1651`) | string | `""` | "Add project starts in" | threads | – | ✓ |
| `ghqCloneLayout` (`S:1653`) | bool | `false` | Clone into `<base>/<host>/<owner>/<repo>` | threads | – | ✓ |
| `projectSettingsOverrides` (`S:1533`) | `Record<ProjectId, ProjectSettingsOverrides>` (§3) | `{}` | Per-project overrides | any page with scope = project | – | ✗ |
| `projectAgentBrowserAccessOverrides` / `projectAutoPullOverrides` / `projectScriptOverrides` (`S:1510,1517,1520`) | legacy per-project maps | `{}` | **Legacy**, derived from `projectSettingsOverrides` on encode (`S:1770-1845`) | – | – | ✗ |
| `projectSettingsFolded` (`S:1538`) | bool | `false` | One-time migration marker | – (internal) | – | ✓ (listed) |

### 2.5 Providers, models, usage, text generation

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `providerInstances` (`S:1692`) | `Record<instanceId, ProviderInstanceConfig>` (§7) | `{}`. Implicit `codex` and `claudeAgent` default instances are enabled (`S:2003-2008`) | Agent harness instances | providers | `providerInstances[id].enabled` only | ✓ (whole instance, or per driver under `limits.providers`) |
| `favorites` (`S:1456`) | `{provider,model}[] \| null` | `null` (null = not yet migrated) | Favourite models | providers / model picker | – | ✓ |
| `providerModelPreferences` (`S:1457`) | `Record<instanceId,{hiddenModels[],modelOrder[]}> \| null` | `null` | Hidden models and order | providers → Models | – | ✓ |
| `providerDisplayNamesMigrated` (`S:1540`) | bool | `false` | Migration marker | – | – | ✓ (listed) |
| `providerHealthRefreshInterval` (`S:1618`) | ms | `300000` | Provider health polling | providers ("Health check interval") | – | ✓ |
| `enableProviderUpdateChecks` (`S:1478`) | bool | `true` | Check for harness CLI updates | maintenance | – | ✓ |
| `textGenerators` (`S:1707`) | `Record<id, TextGeneratorConfig>` (§8) | `{}` | Lightweight model APIs | providers ("Text generators") | – | ✓ |
| `usageLimitSources` (`S:1704`) | `Record<sourceId, UsageLimitSourceConfig>` (§9) | `{}` | CLIProxyAPI hubs and HTTP quota sources | providers ("Usage providers") | – | ✓ |
| `usageHistoryRetentionDays` (`S:1714`) | int > 0 \| `"unlimited"` | `92` | Usage history retention | **file-only** (`docs/user/usage.md:13`) | – | ✓ |
| `usagePriceOverrides` (`S:1718`) | `Record<model,{inputCostPerMillionTokens, outputCostPerMillionTokens, cacheReadCostPerMillionTokens?, cacheWriteCostPerMillionTokens?}>` (`S:665-670`) | `{}` | Custom prices | Usage page → Model prices (`apps/web/src/components/usage/UsagePriceOverrides.tsx`) | – | ✓ |
| `usageModelAliases` (`S:1722`) | `Record<model,targetModel>` | `{}` | "Map to" merging | Usage page | – | ✓ |
| `usageModelFilter` (`S:1727`) | `{include?:[{provider?,model}], exclude?:[...]}` (`packages/contracts/src/usage.ts:136-139`) | absent | Filter models in usage | **file-only** (`S:1726`; `docs/user/usage.md:21`) | – | ✓ |

### 2.6 Tools, MCP, skills

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `mcpServers` (`S:1729`) | `Record<name, McpServerConfig>` (§11) | `{}` | MCP servers added to every provider session | tools | ✓ (sparse merge) | ✓ |
| `disabledSkills` (`S:1731`) | string[] | `[]` | Skills hidden from agents | tools (UNVERIFIED which control; documented as file edit, `docs/user/tools.md:85`) | ✓ (`Record<name,bool>`) | ✓ |
| `disabledAgentMcpServers` (`S:1604`) | string[] | `[]` | Agent-config MCP servers T3 sessions skip | tools ("Found in your agents") | – | ✓ |
| `dismissedMcpSignIns` (`S:1600`) | string[] | `[]` | Dismissed sign-in notices | in-thread (`apps/web/src/components/chat/McpSignInAction.tsx`) | – | ✓ |
| `mcpGatewayEnabled` (`S:1598`) | bool | `false` | Beta OAuth MCP gateway | labs | – | ✓ |

### 2.7 Browser, devices, preview

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `enableAgentBrowserAccess` (`S:1489`) | bool | `true` | Agents drive preview browser | browser | ✓ | ✓ |
| `enablePreviewTunnel` (`S:1491`) | bool | `true` | Clients reach host loopback via `/api/preview/tunnel` | access ("Preview tunnel") | – | ✓ |
| `enableDeviceSupport` (`S:1546`) | bool | `false` | Device panel | devices | – | ✓ |
| `enableAgentDeviceAccess` (`S:1544`) | bool | `false` | Agents control devices | devices | ✓ | ✓ |
| `deviceOnboardingCompleted` (`S:1547`) | bool | `false` | UI marker | – (right-panel flow) | – | ✓ |
| `deviceHosts` (`S:1549`) | SSH hosts `{kind:"ssh",id,label,target,identityFile?,port?}` (`packages/contracts/src/device.ts:22-30`) | `[]` | Remote simulator hosts | devices | – | ✓ |
| `easDeviceHosts` (`S:1550`) | `{kind:"eas",id,label,appId?,accessToken(secret),maxSessionMinutes,idleMinutes,maxConcurrentSessions}` (`device.ts:37-60`) | `[]` | Expo EAS | devices | – | ✓ |
| `simlockDeviceHosts` (`S:1551`) | `{kind:"simlock",id,label,gatewayUrl,agentToken(secret),maxLeases,maxLeaseMinutes}` (`device.ts:76-95`) | `[]` | Simlock pools | devices | – | ✓ |
| `simlockDeviceHostsEnabled` (`S:1553`) | bool | `false` | Alpha gate | labs | – | ✓ |

### 2.8 Voice (server parts)

| Key | Type | Default | Purpose | GUI page | P | Pol |
|---|---|---|---|---|---|---|
| `cloudSpeechCredentials.{openai,xai,openrouter,elevenlabs}` (`S:1447-1452,1492`) | `SettingsSecretValue` | `""` | Cloud STT/TTS keys | voice | – | ✓ |
| `speechModelId` (`S:1497`) | string | `"handy-computer/parakeet-unified-en-0.6b-gguf"` | Local transcription model | voice ("Transcription models") | – | ✓ |
| `speechAcceleration` (`S:1500`) | `"auto"\|"cpu"\|"gpu:<id>"` | `"auto"` | – | voice ("hardware") | – | ✓ |
| `speechModelUnloadTimeout` (`S:1501`) | `"never"\|"immediately"\|"min_2"\|"min_5"\|…` (`speech.ts:168`) | `"min_15"` | – | voice | – | ✓ |
| `speechProjectCustomWords` (`S:1505`) | `{term, aliases[≤8]}[]` | `[]` | Project dictionary | voice | ✓ | ✓ |
| `speechPostProcessingModelSelection` (`S:1507`) | `ModelSelection \| null` | `null` (follows text generation) | Cleanup model | voice | – | ✓ |

### 2.9 Environment identity, appearance defaults, access, maintenance, observability

| Key | Type | Default | Purpose | GUI page / editor | P | Pol |
|---|---|---|---|---|---|---|
| `environmentName` (`S:1641`) | string ≤64 | `""` (= machine name) | Name on every device | connections/access (Rename), **CLI `t3 environment name`** | – | ✓ |
| `environmentIcon` (`S:1637`) | `"server"\|"cloud"\|"linux"\|"desktop"\|"laptop"\|"mac-mini"\|"mac-studio"` \| null (`environment.ts:38-46`) | `null` | Icon | access ("Environment icon") | – | ✓ |
| `defaultTheme` (`S:1626`) | string ≤64 | `""` | Environment theme pushed to clients once per set | **CLI `t3 theme set/clear`**, agents (`t3_theme_set`) | – | ✓ |
| `defaultThemeSetAt` (`S:1628`) | string | `""` | Set marker | (theme service) | – | ✓ |
| `defaultAppearance` (`S:1631`) | `""\|"light"\|"dark"\|"system"` | `""` | – | theme service | – | ✓ |
| `defaultAppearanceSetAt` (`S:1634`) | string | `""` | – | theme service | – | ✓ |
| `requireConnectDeviceApproval` (`S:1485`) | bool | `false` | New **T3 Connect** device keys need approval | access | – | ✓ |
| `keepAwakeWhileAgentsWork` (`S:1483`) | bool | `true` | OS sleep inhibitor | maintenance | – | ✓ |
| `backgroundActivity` (`S:1196-1203,1611`) | `{schemaVersion:1, profile:"balanced"\|"performance"\|"battery-saver"\|"custom", baseProfile?, overrides{automaticGitFetchInterval?, providerHealthRefreshInterval?, hostPowerMonitorActiveInterval?, hostPowerMonitorIdleInterval?, pauseWhenHostLocked?, pauseWhenHostLowPower?, pauseWhenClientLowPower?, pauseWhenOnBattery?}}` | profile `"balanced"` | Power/background profile | maintenance ("Background activity") | – | ✓ |
| `backgroundActivityProfile` (`S:1623`) | `"balanced"\|"performance"\|"battery-saver"` | `"balanced"` | Older flat form of the above | maintenance | – | ✓ |
| `workflowsEnabled` (`S:1586`) | bool | `false` | Run workflows | labs | – | ✓ |
| `workflowSkippedRunsKept` (`S:1588`) | int 0-10000 | `500` | Retention | labs | – | ✓ |
| `githubStarPromptDismissed` (`S:1548`) | bool | `false` | UI marker (mirrored in client settings) | – | – | ✓ |
| `observability.{otlpTracesUrl,otlpMetricsUrl,otlpLogsUrl}` (`S:1110-1114`) | string | `""` | OTLP export (**restart needed**) | diagnostics ("OpenTelemetry export") | – | ✗ (`docs/user/managed-policy.md:63`) |

Wire details: settings travel sparse with `{set, reset}` patches and a defaults digest (`S:1749-1781, 1913-1948`). The update RPCs are `server.getSettings`, `server.updateSettings`, `server.getConfig` and `subscribeServerConfig` (`packages/contracts/src/rpc.ts:625,655,656,786`).

---

## 3. Project overrides — `projectSettingsOverrides[projectId]` (`S:1282-1350`)

Inheritance: **Project override → Environment setting → `t3.json` → built-in default** (`docs/user/project-settings.md:11`). An absent key inherits. For 5 nullable keys `null` is a real value (`defaultModelSelection, sourceControlWriterModelSelection, reviewGuideModelSelection, pullRequestMergeMethod, sidebarAutoSettleAfterDays`, `S:1340-1350`). For the others `null` in a patch removes the override. Unknown keys round-trip (`S:1326-1334`).

The 29 keys are `worktreeCleanup, defaultModelSelection, defaultRuntimeMode, defaultThreadEnvMode, newWorktreesStartFromOrigin, worktreeSubmodules, defaultAutoPull, defaultProjectScripts, enableAgentBrowserAccess, enableAgentDeviceAccess, textGenerationModelSelection, threadTitleInstructions, sourceControlWriterModelSelection, reviewGuideModelSelection, reviewGuideInstructions, sourceControlWritingStyle, removeAgentCreditsOnMerge, branchNamingMode, branchNamePrefix, branchNameInstructions, pullRequestMergeMethod, sidebarAutoSettleOnMerge, sidebarAutoSettleAfterDays, sidebarAutoSettleKeepPullRequests, continueThreadsAfterServerUpdate, responseStreamingMode, speechProjectCustomWords, mcpServers, disabledSkills`.

There is one extra key: `providerInstances: Record<instanceId,{enabled?}>`. Toggling a provider per project uses it (`docs/user/project-settings.md:13`).

`mcpServers` here is a **sparse merge per name**. An entry with `transport` adds or replaces a server; an entry without `transport` only switches it on or off (`packages/contracts/src/agentTools.ts:113-121`). `disabledSkills` here is `Record<name,bool>`: `true` hides, `false` re-enables (`agentTools.ts:138-144`).

---

## 4. Project record (DB) — `project.update` (`packages/contracts/src/project.ts:209-257`)

| Field | Type | Editor |
|---|---|---|
| `title` | string | Settings → Projects; `t3 project rename` |
| `workspaceRoot` | path | Settings → Projects (UNVERIFIED UI) ; `t3 project add <path>` |
| `defaultModelSelection` | `ModelSelection\|null` | project scope |
| `autoPull` | bool | Source control (project scope) |
| `projectIcon` | lucide \| emoji \| monogram (`project.ts:131-135`) | Settings → Projects |
| `faviconPath` | path\|null | Settings → Projects |
| `defaultThreadEnvMode` | `local\|worktree\|null` | Threads (project scope) |
| `scripts` | `ProjectScript[]` | Projects → Actions |
| `trackedFolders` (+ `trackFolders`/`untrackFolders` deltas) | `{path,name}[]` ≤128 | Projects → Repositories; `t3 project add --track` |
| `pinned` | bool | Projects / `mod+shift+p` |
| `archived` | bool | Projects |

Delete: `project.delete {force}` (`t3 project remove --force`).

`ProjectScript` = `{id, name, command, icon:"play"|"test"|"lint"|"configure"|"build"|"debug", runOnWorktreeCreate, runOnSettle?, stopOnSettle?, async?, previewUrl?, autoOpenPreview?}` (`project.ts:26-47`).

---

## 5. `t3.json` (repo root; schema URL `https://t3.codes/schema/t3.json`, `t3ProjectFile.ts:8-10`)

| Key | Type | Meaning |
|---|---|---|
| `$schema` | string | – |
| `iconPath` | string ≤512 | Workspace-relative project icon |
| `defaultThreadEnvMode` | `"worktree"\|"local"` | Inherited by `defaultThreadEnvMode` |
| `worktreeSubmodules` | `"recursive"\|"top-level"\|"none"` | Inherited by `worktreeSubmodules` |
| `ignoreRepositories` | string[] | Nested repos to leave out |
| `worktreeLayout.create` / `.remove` | shell command ≤4096 | Custom multi-repo worktree layout. Env `T3_WORKTREE_ROOT, T3_WORKTREE_PROJECT_PATH, T3_WORKTREE_BRANCH, T3_WORKTREE_BASE, T3_WORKTREE_REPOSITORIES, T3_PROJECT_ROOT`; 10-minute limit (`t3ProjectFile.ts:112-134`). Policy `limits.worktreeLayoutCommands:false` disables it. |
| `worktreeSparsePatternsPath` | string ≤512 | Sparse-checkout pattern file |
| `scripts[]` (≤50) | `{name, command, icon?, runOnWorktreeCreate?, runOnSettle?, stopOnSettle?, async?, previewUrl?, autoOpenPreview?}` | Shared project scripts |

Only `defaultThreadEnvMode` and `worktreeSubmodules` take part in settings inheritance (`PROJECT_FILE_BACKED_SETTINGS`, `t3ProjectFile.ts:159-174`). Script processes get `T3CODE_PROJECT_ROOT` and `T3CODE_WORKTREE_PATH` (`packages/shared/src/projectScripts.ts:44-47`).

---

## 6. Model preferences

- Server: `favorites`, `providerModelPreferences` (`S:1456-1459`; `null` = unmigrated, empty = authoritative).
- Client copy (legacy/mirror): `favorites`, `providerModelPreferences` (`S:544-547`). `UnifiedSettings` removes the server copies from the merged view (`S:2171`).
- Patch ops: `setModelFavorites[{provider,model,favorite}]`, `setModelsHidden[{provider,model,hidden}]`, `setProviderModelOrder{provider,modelOrder[]}`, `migrateModelPreferences{…}` (applied under write lock only while still unset) (`S:2184-2201`).
- Custom models: `providerInstances.<id>.config.customModels: (string | {slug, name?, capabilities?{optionDescriptors?, optionProfileId?}})[]` (`packages/contracts/src/model.ts:106-126`). The same field renames built-in models (`docs/user/composer.md:62-73`). Antigravity has no custom models (`docs/user/composer.md:60`).
- Per-thread model/options: `t3 thread configure --provider --model --option id=value` (Codex `reasoningEffort`, Claude `effort`).

---

## 7. Provider instance config (`providerInstances.<instanceId>`)

**Envelope** (`providerInstance.ts:79-87`):

| Field | Type | Notes |
|---|---|---|
| `driver` | slug | one of the drivers below |
| `displayName` | string? | – |
| `accentColor` | string? | – |
| `environment` | `{name, value \| SecretReference, sensitive, valueRedacted?}[]` | Env vars for the harness. Sensitive values go to the secret store (`providerInstance.ts:32-66`) |
| `enabled` | bool? | Resolution: explicit flag, else `config.enabled`, else the driver default (`S:2013-2022`). `grok` is always disabled. |
| `usageAccess` | `"allowed"\|"denied"` | Whether T3 may read local usage files (`providerInstance.ts:74-76`) |
| `config` | unknown | Driver-decoded (below) |

Instance id = slug `^[a-zA-Z][a-zA-Z0-9_-]*$` ≤64. The default instance id equals the driver kind (`providerInstance.ts:7-23,118-120`). Mutations: `create` / `upsert` / `remove` (`providerInstance.ts:97-113`).

**Built-in drivers** (`apps/server/src/provider/builtInDrivers.ts:31-42`; labels from `apps/server/src/policy/managedProviders.ts:69-76` and `packages/provider-*/src/client.ts`):

| Driver kind | Label | Enabled by default | `config` fields (visible in form, in order) | Hidden/extra fields | Source |
|---|---|---|---|---|---|
| `codex` | Codex | ✓ | `binaryPath` (default `codex`), `homePath` (CODEX_HOME), `shadowHomePath`, `launchArgs` | `setupMode: "managed"\|"existing"`, `enabled`, `customModels` | `S:762-816` |
| `claudeAgent` | Claude | ✓ | `binaryPath` (`claude`), `homePath` (CLAUDE_CONFIG_DIR), `autoCompactWindow` (`""` or 100000-1000000), `idleCompaction` (`default\|onReturn\|beforeCacheExpires\|off`), `launchArgs` | `enabled`, `customModels` | `S:841-910` |
| `antigravity` | Antigravity | ✗ | `authMethod` (`oauth-personal\|oauth-business\|gemini-api-key\|agent-platform`), `apiKey` (**secret**), `gcpProject`, `gcpLocation`, `binaryPath` (auto) | `enabled`, `customModels` | `S:912-1000` |
| `cursor` | **Grok Build** (bundled Cursor SDK) | ✗ | none visible | `binaryPath?`, `apiEndpoint?` (kept from the V1 CLI), `enabled`, `customModels` | `packages/provider-cursor/src/settings.ts:5-27`; `docs/user/providers-grok.md:3` |
| `fx` | fx | ✗ | `binaryPath` (`fx`) | `enabled`, `customModels` | `packages/provider-fx/src/settings.ts` |
| `opencode` | OpenCode | ✗ | `binaryPath` (`opencode`), `serverUrl`, `serverPassword` (**secret**) | `enabled`, `customModels` | `packages/provider-opencode/src/settings.ts:15-59` |
| `kiro` | Kiro | ✗ | `binaryPath` (`kiro-cli`) | `enabled`, `customModels` | `packages/provider-kiro/src/settings.ts` |
| `pi` | Pi | ✗ | `binaryPath` (`pi`), `launchArgs` | `enabled`, `customModels` | `packages/provider-pi/src/settings.ts` |
| `muse` | Muse Code | ✗ | `binaryPath` (`muse`) | `enabled`, `customModels` | `packages/provider-muse/src/settings.ts` |
| `acpRegistry` | ACP Registry (no default instance) | ✓ once created | `source` (`registry\|local`), `agentId`, `commandPath`, `authMethodId` | `commandArgs[]`, `distribution` (`auto\|binary\|npx\|uvx`), `enabled`, `customModels` | `packages/provider-acp-registry/src/settings.ts:8-69` |
| `grok` | (legacy) | always disabled | – | – | `S:2016,2032` |

Form metadata (`providerSettingsForm` annotation: `control text\|password\|textarea\|switch\|select`, `placeholder`, `hidden`, `clearWhenEmpty`, `visibleWhen`) is part of the schema (`S:685-760`). The GUI renders forms generically from it, so a TUI could do the same.

Probe timeouts per driver come from env vars (§19). `T3CODE_CODEX_LAUNCH_ARGS` overrides Codex launch args (`apps/server/src/provider/codexLaunchArgs.ts:4-10`).

---

## 8. Text generators (`textGenerators.<id>`, `S:1014-1047`)

`kind: "openaiCompatible"|"anthropic"`, `label?`, `baseUrl` (http(s), no credentials/query/hash, ≤2048), `apiKey` (**secret**), `enabled` (default `true`). The id shares its namespace with provider instances. `server.listTextGeneratorModels{id, config?, refresh?, test?, model?}` lists and tests models (`S:1055-1068`; `rpc.ts:677`).

## 9. Usage-limit sources (`usageLimitSources.<id>`, `S:1002-1011`)

`kind: "cliproxy"|"http"`, `label?`, `url`, `managementKey` (**secret**), `enabled` (default `true`). The HTTP source JSON contract is in `docs/user/usage.md:50-75`. A CLIProxyAPI hub pools Codex, Claude and Grok accounts (`docs/user/usage.md:46-48`).

---

## 10. Secrets

- **Secret-valued fields** (`SettingsSecretValue` = literal string **or** `{provider, reference}`, `packages/contracts/src/settingsSecretValue.ts:13-16`; `secretReference.ts:23-27`). Literals go to the secret store and are redacted to clients (`SECRET_REDACTED`, `apps/server/src/settingsSecrets.ts`). The fields are: `antigravity.config.apiKey`, `opencode.config.serverPassword`, `providerInstances.*.environment[sensitive]`, `usageLimitSources.*.managementKey`, `textGenerators.*.apiKey`, `cloudSpeechCredentials.*`, `easDeviceHosts[].accessToken`, `simlockDeviceHosts[].agentToken`, `sourceControlHosts.<kind>.tokens.*`, `.signIns.*`, GitCafe `token`, Bitbucket `accessToken`/`apiToken`, `mcpServers.*.transport.env[sensitive]`, `.headers[sensitive]`, `.oauth.clientSecret`.
- **Secret providers** (`secretProviders.<id>`, `S:1087-1105`): `{kind, label (≤64), config}`. The only kind is `one_password`, with `config: {account}` (`packages/secret-provider-onepassword/src/shared/definition.ts:21-35`). References look like `op://vault/item/field`. The Settings → Secrets UI is gated by feature flag `secret_providers` (`packages/shared/src/FeatureFlags.ts:16`; `docs/user/secrets.md:5`).
- **1Password headless auth** comes from the server env: `OP_SERVICE_ACCOUNT_TOKEN` **or** `OP_CONNECT_HOST` + `OP_CONNECT_TOKEN`, set in `service.env` and applied with a restart (`docs/user/secrets-1password-service-account.md:9`; `docs/user/secrets-1password-connect.md:10`).
- **In-thread secret requests** (`request_secret` cards) are runtime, not settings (`docs/user/secrets.md:24-29`).
- **Removing** a secret provider clears the fields that reference it (`S:2437-2440`).

## 11. MCP servers & skills (`packages/contracts/src/agentTools.ts:30-160`)

- `McpServerName`: pattern `^[a-z][a-z0-9_-]*$`, ≤48 chars. `t3-code` and `t3-code-direct` are reserved (`agentTools.ts:25-41`; corrected from "`t3`").
- `McpServerConfig = {enabled (default true), transport}`, where `transport` is one of:
  - `{type:"stdio", command, args[], env: McpServerVariable[]}`
  - `{type:"http", url, headers: McpServerVariable[], oauth?: {clientId, issuer?, tokenEndpoint?, clientSecret?}}`
- `McpServerVariable = {name, value, sensitive, valueRedacted?, storedAs?}`.
- The **file form is more lenient** than this stored form. Docs show the "JSON from a server's docs" form (`{command,args}` / `{url,headers}`) plus `${NAME}`, `${NAME:-default}` and `${env:NAME}` interpolation from the server env and login shell (`docs/user/tools.md:19-40`).
- Thread-level overrides: `ThreadToolOverrides {mcpServers: Record<name,bool>, skills: Record<name,bool>}` (`agentTools.ts:153-156`).
- Agents can edit through `t3_mcp_servers_read` / `t3_mcp_server_update` (T3 MCP tools; `apps/server/src/mcp/toolkits/environment/tools.ts:99-120`).

---

## 12. Client settings (`ClientSettingsSchema`, `S:433-654`), 93 keys, per device

| Key | Type | Default | GUI page |
|---|---|---|---|
| `notificationMode` (434) | `off\|notifications\|sound\|notifications-and-sound` | `off` | general |
| `inAppNotificationsEnabled` (437) | bool | false | general |
| `diffColorScheme` (438) | `red-green\|blue-orange` | red-green | diffs |
| `chatWidth` (441) | `comfortable\|wide\|full` | comfortable | appearance |
| `htmlPreviewWidth` (442) | `chat\|wide\|full` | chat | appearance |
| `usageLimitsShowUsed` (445) | bool | false | general |
| `effortDisplay` (446) | `label\|bars` | label | appearance |
| `loadBalancingEnabled` (447) | bool | false | connections |
| `loadBalancingWeights` (448) | `Record<string, 0-100>` | {} | connections |
| `appearanceContrast` (449) | int 50-200 | 100 | appearance |
| `panelAnimationDurationMs` (453) | int 0-400 | 0 | appearance |
| `browserDefaultViewport` (456) | `{_tag:fill}\|{freeform,w,h}\|{preset,…}` (`preview.ts:110-118`) | fill | browser |
| `browserDefaultZoomFactor` (459) | one of 0.25…5.0 (`preview.ts:127-134`) | 1.0 | browser |
| `browserDefaultAppearance` (462) | `system\|light\|dark` | system | browser |
| `browserRecordingFrameRate` (465) | 30\|60 | 30 | browser |
| `browserRecordingShowKeyPresses` (468) | bool | false | browser |
| `browserRecordingShowMousePresses` (471) | bool | false | browser |
| `browserLinkTarget` (475) | `system\|app` | system | browser |
| `browserSearchEngine` (479) | `duckduckgo\|google\|bing\|brave\|kagi\|ecosia\|custom` | duckduckgo | browser |
| `browserCustomSearchUrl` (484) | string ≤2048 (`%s`) | "" | browser |
| `browserAutoShowFloatingPreview` (488) | bool | true | browser |
| `browserProfiles` (492) | `{id,name,kind}[]` (`browserProfile.ts:21-34`) | [] (+ built-ins default/incognito) | browser |
| `browserDefaultProfileId` (496) | string | "default" | browser |
| `confirmQuit` (500) | `direct\|hold\|double-click` (legacy bool) | hold | general |
| `confirmThreadArchive` (503) | bool | false | general |
| `confirmTerminalClose` (504) | bool | true | general |
| `confirmThreadDelete` (505) | bool | true | general |
| `confirmThreadUnpin` (506) | bool | false | general |
| `diffFilesCollapsed` (507) | bool | true | diffs |
| `diffIgnoreWhitespace` (508) | bool | true | diffs |
| `diffLayout` (509) | `stacked\|split` | stacked | diffs |
| `environmentIdentificationMode` (510) | `artwork\|nightly-artwork\|dev-artwork\|pill\|none` | artwork | appearance |
| `glassOpacity` (513) | int 40-100 | 80 | appearance |
| `fontSizeInterface` (516) | 12-20 | 16 | appearance |
| `fontSizePrompt` (519) | 12-20 | 14 | appearance |
| `fontSizeCode` (522) | 10-18 | 13 | appearance |
| `fontSizeTerminal` (525) | 8-20 | 12 | appearance |
| `fontFamilyCode` / `fontFamilyComposer` / `fontFamilySans` / `fontFamilyTerminal` (528-531) | string ≤200 | "" | appearance |
| `fontSmoothing` (533) | bool | true | appearance |
| `onboardingCompletedAt` (535) | string\|null | null | – (first-run flow) |
| `githubStarPromptDismissed` (539) | bool | false | – (prompt) |
| `persistComposerContextStrip` (540) | bool | false | appearance ("Composer context") |
| `favorites` (544) / `providerModelPreferences` (545) | as server | []/{} | providers (mirror) |
| `pullRequestMergeMethodOverrides` (548) | `Record<repo, mergeMethod>` | {} | – (PR action menu) |
| `pullRequestLinksOpenInApp` (553) | bool | true | diffs |
| `composerRichTextEnabled` (555) | bool | true | chat |
| `sendShortcut` (556) | `enter\|mod-enter-multiline\|mod-enter` | enter | chat |
| `followUpBehavior` (559) | `queue\|steer` | steer | chat |
| `sideThreadOpenTarget` (562) | `panel\|main` | panel | chat |
| `proactivePanelsEnabled` (565) | bool | false | diffs |
| `showSkillsInSlashMenu` (566) | bool | true | chat |
| `boringSidebarEnabled` (567) / `boringSidebarMultilineRows` (568) | bool | false | labs |
| `threadPopoutWindowsEnabled` (571) | bool | false | labs |
| `toolCallVisibility` (574) | `showAll\|hideSuccessful\|hideAll\|zen` | showAll | chat |
| `screenReaderAnnouncements` (577) | `status\|messages\|everything` | status | chat |
| `screenReaderWindowTitle` (580) | bool | false | chat |
| `threadDetailsUsageEnabled` (582) | bool (retired) | false | – |
| `threadDetailsItems` (585) | `Record<id,bool>` | {} | appearance |
| `threadDetailsOrder` (590) | string[] | [] | – (thread details card drag) |
| `sidebarRowLayout` (595) | `Record<line, id[]>` | {} | appearance |
| `sidebarWorkingShelfEnabled` (598) | bool | true | general |
| `sidebarProjectGroupingMode` (599) | `repository\|repository_path\|separate` | repository | general |
| `sidebarProjectGroupingOverrides` (602) | `Record<key, mode>` | {} | projects |
| `sidebarProjectSortOrder` (606) | `updated_at\|created_at\|manual` | updated_at | general |
| `sidebarThreadSortOrder` (609) | `updated_at\|created_at` | updated_at | – (command palette / sidebar) |
| `timestampFormat` (612) | `locale\|12-hour\|24-hour` | locale | general |
| `voiceMicrophone` (616) | string (superseded) | "" | – |
| `voiceMicrophones` (618) | `({kind:default}\|{kind:device,deviceId,label})[]` | [] | voice |
| `voiceShortcutMode` (621) | `auto\|hold\|toggle` | auto | voice |
| `readAloud` (622) | `{provider: off\|system\|local\|xai\|openrouter\|elevenlabs, environmentId, model, voice, speed 0.7-1.5, language, skipCodeBlocks, backgroundPlayback}` (`readAloud.ts:24-63`) | provider off | voice |
| `speechLanguage` (623) | string | "auto" | voice |
| `speechTranslateToEnglish` (624) | bool | false | voice |
| `speechCustomWords` (625) | `{term,aliases[]}[]` | [] | voice |
| `speechSilenceFiltering` (626) / `speechStreaming` (627) / `speechRemoveFillerWords` (628) | bool | true | voice |
| `speechPostProcessingPrompt` (629) | `{mode: default\|custom, customInstructions}` | default | voice |
| `speechCorrectionWord` (634) | string ≤50 | "" | voice |
| `language` (636) | locale or "system" | "en" | general |
| `snapShotEnabled` (637) | bool | false | snap-shot |
| `snapShotIncludeAccessibility` (638) | bool | true | snap-shot |
| `snapShotShortcut` (641) | both-shift-keys \| modifier-pair \| key chord | both-shift-keys | snap-shot |
| `snapShotPlaySound` (644) / `snapShotFlash` (648) / `snapShotAnimations` (649) | bool | true | snap-shot |
| `snapShotSound` (645) | `soft-pop\|camera-shutter` | soft-pop | snap-shot |
| `wordWrap` (650) | bool | true | appearance |
| `mathRenderingEnabled` (653) | bool | false | appearance |

`VoiceTranscriptionDestination` (`S:417-430`) is defined in the schema but is **not** a `ClientSettingsSchema` key. Its storage is per-device grant state, e.g. `t3code:voice-audio-grant:v1` (UNVERIFIED).

## 13. Other per-device preferences outside `ClientSettings` (web `localStorage`)

Preference-like keys found in `apps/web/src`: `t3code:theme`, `t3code:theme-appearance-mode`, `t3code:theme-follow-system`, `t3code:theme-halves:v1`, `t3code:themes:v1` (custom themes, `apps/web/src/themePalette.ts:49`), `t3code:environment-themes:v1`, `t3code:typography-advanced` (separate fonts, `apps/web/src/appearanceFonts.ts:20`), `t3code:hidden-navigation-entries:v1` (general → Navigation entries), `t3code:usage-page-preferences:v1`, `t3code:last-editor`, `t3code:sidebar:*` collapse states.

All other `t3code:*` keys are UI state or caches: drafts, panel widths, renderer state and so on (about 72 keys in total). Theme selection is **per device** (`docs/user/appearance.md:3`).

## 14. Desktop app settings (`desktop-settings.json`, `apps/desktop/src/settings/DesktopAppSettings.ts:78-120`)

| Field | Default | Edited in |
|---|---|---|
| `customFrontend` | null (`{directory}` or `{server, publicKey}`) | `docs/user/custom-frontends.md` |
| `localEnvironmentEnabled` | true | connections ("Local environment") |
| `linuxPasswordStore` | platform default | (UNVERIFIED UI) |
| `mainWindowBounds`, `mainWindowMaximized` | null/false | window state |
| `serverExposureMode` | `"local-only"` | access ("Network access"); restarts the desktop backend |
| `tailscaleServeEnabled`, `tailscaleServePort` | false / default port | access ("Tailscale HTTPS") |
| `updateChannel`, `updateChannelConfiguredByUser` | `"latest"`, false | about ("Update track") |
| `wslBackendEnabled`, `wslMode`, `wslDistro`, `wslOnly` | false/–/null/false | access ("WSL backend") |

Saved environments live in `saved-environments.json` (desktop) or `localStorage` (web) (`DesktopEnvironment.ts:204`).

---

## 15. Keybindings (`keybindings.json`)

- Rule: `{key (≤64), command, when? (≤256)}`; max 256 rules (`packages/contracts/src/keybindings.ts:141-160`). The last matching rule wins (`docs/user/keybindings.md:80`). Invalid rules are ignored. An unparseable file falls back to defaults. New defaults are added on startup without overwriting customized commands (`docs/user/keybindings.md:61-64`).
- Key syntax: `+`-joined `mod`, `cmd`/`meta`, `ctrl`/`control`, `alt`/`option`, `shift` + one key; `space`, `esc` aliases (`packages/shared/src/keybindings.ts:178-248`).
- When-grammar: identifiers, `!`, `&&`, `||`, parentheses; max depth 64 (`packages/shared/src/keybindings.ts:250-382`). Unknown identifiers evaluate false.
- **When-context identifiers (17)**: `terminalFocus, terminalOpen, previewFocus, previewOpen, rightPanelOpen, modelPickerOpen, usagePageOpen, composerFocus, draftThreadRoute, turnRunning, composerEmpty, editableFocus, isMac, isWeb, isDesktop, true, false` (`docs/user/keybindings.md:72`; `apps/web/src/components/settings/KeybindingsSettings.logic.ts:73-86`).
- **Command ids (94 static + pattern)** (`keybindings.ts:10-124`):
  - workspace/navigation: `workspace.focusNext, workspace.focusPrevious, sidebar.toggle, navigation.back, navigation.forward`
  - terminal: `terminal.toggle, terminal.split, terminal.splitVertical, terminal.new, terminal.close, terminal.previous, terminal.next`
  - panels: `rightPanel.toggle, rightPanel.new, threadPanel.toggle, rightPanel.toggleMaximized, rightPanel.close, view.reopenClosed, diff.toggle`
  - PR: `pullRequest.copyNumber`
  - preview: `preview.toggle, preview.refresh, preview.focusUrl, preview.zoomIn, preview.zoomOut, preview.resetZoom, preview.find`
  - palettes: `commandPalette.toggle, filePicker.toggle, projectSearch.toggle`
  - usage: `usage.open, usage.cost, usage.tokens, usage.limits, usage.period.day, usage.period.week, usage.period.month, usage.period.quarter`
  - theme: `theme.select, appearance.cycle, themeEditor.toggle`
  - composer: `composer.stash, composer.sendAlternate, composer.sendBackground, composer.sendAndNewThread, composer.sendAndNextThread, composer.dictation, composer.host, composer.cycleHost, composer.effort, composer.increaseEffort, composer.decreaseEffort, composer.mode, composer.workspace, composer.previousWorktree, composer.branch`
  - chat: `chat.new, chat.newLocal, chat.newWithoutProject, chat.find, chat.citeSelection`
  - editor: `editor.openFavorite`
  - model picker: `modelPicker.toggle, modelPicker.previousProvider, modelPicker.nextProvider, modelPicker.jump.1…9`
  - thread: `thread.stop, thread.steerQueuedMessage, thread.editQueuedMessage, thread.previous, thread.next, thread.copyReference, thread.settle, thread.pin, thread.popout, thread.regenerateTitle, thread.undo, thread.jump.1…9`
  - scripts: `script.<id>.run` (id `^[a-z0-9][a-z0-9-]*$` ≤24)
- **Defaults**: 96 rules (`packages/shared/src/keybindings.ts:62-176`). The live host file also has 96 entries. Unbound by default: `composer.cycleHost, composer.increaseEffort, composer.decreaseEffort, thread.popout, thread.regenerateTitle, chat.citeSelection`.
- These are **GUI (DOM) keys**. A TUI would need its own key namespace; terminal key limits are covered in the `research/opentui-capabilities` branch.

## 16. Themes

- Server keys `defaultTheme`/`defaultAppearance` (+ `SetAt`) are pushed once per set to web and desktop clients served by this server. Remote connections and `app.t3.codes` do not apply them (`docs/user/appearance.md:48-50`).
- Published themes: `userdata/themes/<id>.json`, either the full export or the minimal form `{name, appearance, canvas, accent, colors{…}, css?}`, plus an optional `<id>.jpg/png/webp` ≤16 MB. Reserved ids: `system`, `light`, `dark`, built-ins (`docs/user/appearance.md:62-90`). The directory is watched (`apps/server/src/environmentTheme.ts:353-380`).
- CLI: `t3 theme set <id|path> [--id]`, `t3 theme clear`, `t3 theme show`. Agents: `t3_theme_read`/`t3_theme_set`.
- Client: custom themes, custom CSS and background images are stored per device (§13).

## 17. Workflows

- Gate: `workflowsEnabled` (default false). Retention: `workflowSkippedRunsKept` (500).
- Location: `<T3 home>/workflows/*.ts` or the path in `T3CODE_WORKFLOWS` (a folder or a single file) (`WorkflowRuntime.ts:43-44`). Dot-files and subfolders are ignored. Files are hot-reloaded after a 300 ms settle (`WorkflowRuntime.ts:46-47`; `docs/user/workflows.md:13,38`).
- CLI: `t3 workflow start|list|show|resume|cancel|signal|withdraw|questions|hooks|store {list,set,delete}` (§22).
- Policy `limits.webhookTasks:false` disables workflow and scheduled-task webhooks.

## 18. Managed policy (`ManagedPolicyDocument`, `packages/contracts/src/managedPolicy.ts:132-139`)

| Key | Type | Meaning |
|---|---|---|
| `schemaVersion` | `1` | required |
| `organization` | string | required; shown as "Managed by …" |
| `supportUrl` | string? | – |
| `settings` | `Record<dotPath, {value, locked}>` | Any `t3 policy settings` path. `locked:false` = default, `locked:true` = enforced |
| `limits.maxRuntimeMode` | RuntimeMode | Permission-mode ceiling. Also locks provider launch fields |
| `limits.clients` | `("desktop"\|"local-browser"\|"remote")[]` | Allowed client kinds |
| `limits.connect` | bool | `false` turns T3 Connect off |
| `limits.webhookTasks` | bool | – |
| `limits.telemetry` | bool | Off only |
| `limits.browserCookieImport` | bool | – |
| `limits.previewTunnel` | bool | – |
| `limits.worktreeLayoutCommands` | bool | – |
| `limits.linkedEnvironments` | bool | – |
| `limits.providers.allowedDrivers` | driver[] | – |
| `limits.providers.instances.<driver>` | `{locked, environment[{name,value}], binaryPath?, launchArgs?}` | Per-driver pins |
| `limits.updates` | `{mode:"auto"\|"off", feedUrl?(https), allowNightly?}` | – |

Unknown keys are rejected and refuse startup. The policy loads at **startup only**. Locations: Linux `/etc/t3code/policy.json`; macOS `/Library/Application Support/T3Code/policy.json` or a `com.t3tools.t3code` profile; Windows `C:\Program Files\T3Code\policy.json` or `HKLM\SOFTWARE\Policies\T3Tools\T3Code\Policy` (`docs/user/managed-policy.md:34-42,58-60`). The dev override is `T3CODE_DEV_MANAGED_POLICY_PATH` (`apps/server/src/policy/ManagedPolicy.ts:201`).

---

## 19. `T3CODE_*` environment variables (runtime, user- or operator-facing)

All are read at process start, so changes **need a restart**. For the service, put them in `~/.t3/service.env`. `PATH`, `T3CODE_HOME`, `T3_BOOT_SERVICE_UNIT` and `T3_SERVICE_LAUNCHER_CONTEXT` cannot be overridden there (`docs/user/background-service.md:28-38`).

| Var | Meaning | Source |
|---|---|---|
| `T3CODE_HOME` | T3 home (= `--base-dir`) | `apps/server/src/serviceLauncher.ts:337`; CLI help |
| `T3CODE_MODE` | `web\|desktop` (= `--mode`) | `apps/server/src/cli/config.ts:136` |
| `T3CODE_PORT` | port (default 3773, `config.ts:29`) | `cli/config.ts:140` |
| `T3CODE_HOST` | bind host; overrides `T3CODE_LAN` | `cli/config.ts:141`; `docs/user/background-service.md:24` |
| `T3CODE_LAN` | LAN and tailnet listen (= `--lan`; `t3 up --lan` writes it) | `cli/config.ts:177` |
| `T3CODE_NO_BROWSER` | = `--no-browser` | `cli/config.ts:153` |
| `T3CODE_BOOTSTRAP_FD` | = `--bootstrap-fd` | `cli/config.ts:157` |
| `T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD` | = flag | `cli/config.ts:161` |
| `T3CODE_LOG_WS_EVENTS` | = `--log-ws-events` | `cli/config.ts:165` |
| `T3CODE_TAILSCALE_SERVE`, `T3CODE_TAILSCALE_SERVE_PORT` | Tailscale Serve | `cli/config.ts:169-173` |
| `T3CODE_LOG_LEVEL` | log level | `cli/config.ts:107` |
| `T3CODE_TRACE_FILE`, `T3CODE_TRACE_MAX_FILES`, `T3CODE_TRACE_MAX_BYTES`, `T3CODE_TRACE_MIN_LEVEL`, `T3CODE_TRACE_TIMING_ENABLED`, `T3CODE_TRACE_BATCH_WINDOW_MS` | local trace file | `cli/config.ts:98-113` |
| `T3CODE_OTLP_TRACES_URL`, `T3CODE_OTLP_METRICS_URL`, `T3CODE_OTLP_LOGS_URL`, `T3CODE_OTLP_HEADERS`, `T3CODE_OTLP_PROTOCOL`, `T3CODE_OTLP_EXPORT_INTERVAL_MS`, `T3CODE_OTEL_SDK_DISABLED` | OTLP (env counterpart of `observability`) | `cli/config.ts:114-133`; `packages/shared/src/otelEnvironment.ts:256` |
| `T3CODE_TELEMETRY_ENABLED` (also `DO_NOT_TRACK`) | product analytics opt-out | `apps/server/src/telemetry/AnalyticsService.ts:77`; `docs/user/telemetry.md:12` |
| `T3CODE_TERMINAL_SHELL` | shell for new terminals | `apps/server/src/terminal/Manager.ts:3486`; `docs/user/terminal.md:7` |
| `T3CODE_<DRIVER>_PROBE_TIMEOUT_MS` (CODEX, CLAUDE, CURSOR, ANTIGRAVITY, KIRO, FX, PI, MUSE, OPENCODE, ACP_REGISTRY, OTHER) | harness probe timeouts | `docs/user/install.md:107-120` |
| `T3CODE_CODEX_LAUNCH_ARGS` | Codex launch arg override | `apps/server/src/provider/codexLaunchArgs.ts:4` |
| `T3CODE_CLAUDE_CLI` | **Not user-facing** (corrected): an internal marker that T3 sets to a random UUID in the environment of each spawned Claude CLI. It is used to find and stop the CLI's detached descendants (`ClaudeAdapterV2.ts:442-443,2048-2061`). It is not a binary override; the binary is set with `providerInstances.<id>.config.binaryPath` | `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts:443` |
| `T3CODE_CONTEXT_HANDOFF_TOKEN_CAP` | handoff budget (default 16000, 1024-64000) | `packages/provider-core/src/server/handoffBudget.ts:17`; `docs/user/portable-handoffs.md:18` |
| `T3CODE_WORKFLOWS` | workflows folder/file | `WorkflowRuntime.ts:44` |
| `T3CODE_FEATURE_FLAGS` | §20 | `packages/shared/src/FeatureFlags.ts:13` |
| `T3CODE_SERVER_BROWSER_SANDBOX=0` | disable Chrome sandbox | `apps/server/src/preview/PreviewBrowserHost.ts:15` |
| `T3CODE_PORT_DISCOVERY` | dev-server port discovery | `apps/server/src/preview/PortScanner.ts:97` |
| `T3CODE_MCP_WEBHOOK_ALLOWED_HOSTS` | MCP webhook host allowlist | `apps/server/src/mcp/McpWebhookTransport.ts:13` |
| `T3CODE_HOST_ID` | usage host id override | `apps/server/src/usage/UsageService.ts:479` |
| `T3CODE_ENVIRONMENT_LABEL`, `T3CODE_ENVIRONMENT_MACHINE_KIND` | identity overrides | `apps/server/src/environment/ServerEnvironmentLabel.ts:198`; `ServerEnvironmentMachine.ts:150` |
| `T3CODE_BITBUCKET_API_BASE_URL`, `T3CODE_BITBUCKET_ACCESS_TOKEN`, `T3CODE_BITBUCKET_EMAIL`, `T3CODE_BITBUCKET_API_TOKEN` | Bitbucket credentials (env form) | `packages/source-control-bitbucket/src/server/BitbucketApi.ts:53-62` |
| `T3CODE_LINEAR_API_URL` | Linear API base | `packages/issue-tracker-linear/src/server/LinearApi.ts:60` |
| `T3CODE_PROTECT` | service-protection marker (UNVERIFIED) | `apps/server/src/cloud/serviceProtection.ts:118` |
| `T3CODE_PROVIDER_COMMIT_BATCHING` | internal tuning | `apps/server/src/orchestration-v2/ProviderCommitBatch.ts:25` |
| `T3CODE_INSTALL_BIN_DIR`, `T3CODE_RELEASE_BASE_URL`, `T3CODE_VERSION`, `T3CODE_CHANNEL` | install/update | `apps/server/src/cli/update.ts:291`; `packages/shared/src/cliRelease.ts:9`; `docs/user/install.md:23` |
| **Connect/cloud only**: `T3CODE_RELAY_URL`, `T3CODE_HOSTED_APP_URL`, `T3CODE_CLERK_PUBLISHABLE_KEY`, `T3CODE_CLERK_CLI_OAUTH_CLIENT_ID`, `T3CODE_CLERK_JWT_TEMPLATE`, `T3CODE_CLOUDFLARED_PATH`, `T3CODE_RELAY_CLIENT_OTLP_TRACES_{URL,TOKEN,DATASET}` | relay/auth/tunnel | `apps/server/src/cloud/publicConfig.ts:105-188`; `packages/shared/src/relayClient.ts:34` |
| Injected into child processes (not user-set) | `T3CODE_THREAD_ID`, `T3CODE_PROJECT_ROOT`, `T3CODE_WORKTREE_PATH` | `PortScanner.ts:86`; `packages/shared/src/projectScripts.ts:44-47` |
| Desktop-only | `T3CODE_DISABLE_AUTO_UPDATE`, `T3CODE_DESKTOP_*` | `apps/desktop/src/app/DesktopConfig.ts:60` |

Build, dev, test and benchmark-only names (`T3CODE_DEV_*`, `T3CODE_TEST_*`, `*_BENCHMARK_*`, `T3CODE_TRANSFER_BUDGET_*`, `T3CODE_BUILD_*__`, `T3CODE_IOS_*`, `T3CODE_ANDROID_*`, signing vars) are excluded. The repo-wide frequency list came from `grep -rhoE "\bT3CODE_[A-Z0-9_]+"`.

Other third-party env vars that T3 reads and documents: `GH_TOKEN`/`GITHUB_TOKEN`, `SRC_TOKEN`, `CAFE_TOKEN`/`CAFE_HOST`, `CURSOR_API_KEY`/`CURSOR_AUTH_TOKEN`, `OP_*`, `DO_NOT_TRACK`.

## 20. Feature flags (`T3CODE_FEATURE_FLAGS`, comma list, `name` or `name=value`)

`secret_providers` (bool), `tanstack_source` (bool), `github_app_client_id=<id>` (string) (`packages/shared/src/FeatureFlags.ts:15-20`). Read once at start. Also imported from the login shell (`apps/server/src/os-jank.ts:36-42`).

## 21. `service.env`

`~/.t3/service.env` holds literal `KEY=VALUE` lines with no expansion. It survives updates and uninstall. Edit it and then run `t3 service restart`. `t3 up --lan/--no-lan` writes `T3CODE_LAN` (`docs/user/background-service.md:24-38`).

---

## 22. The `t3` CLI (v0.1.16, from `--help`)

Global flags: `--help/-h`, `--version/-v`, `--wizard`, `--completions <bash|zsh|fish|powershell|sh|pwsh>`, `--log-level <all|trace|debug|info|warn|warning|error|fatal|none>`.

| Command | Flags / args | Settings-relevant? | Connect-only? |
|---|---|---|---|
| `t3 [cwd]` / `t3 serve [cwd]` | `--mode web\|desktop`, `--port`, `--host`, `--base-dir`, `--dev-url`, `--no-browser`, `--bootstrap-fd`, `--auto-bootstrap-project-from-cwd` (root only), `--log-ws-events`, `--tailscale-serve`, `--tailscale-serve-port`, `--lan` | runtime config (= env vars) | no |
| `t3 app [path]` | `--base-dir` | – | no |
| `t3 pair` | `--scope` (17 scopes), `--ttl`, `--label`, `--tailscale`, `--tailscale-serve-port` | access | relay scopes only |
| `t3 auth pairing create\|list\|revoke <id>` | create: `--scope --ttl --label --base-url --json` | access | no |
| `t3 auth session issue\|list\|revoke <id>` | issue: `--scope --ttl --label --subject --token-only --json` | access | no |
| `t3 auth connect-device list\|approve <code>\|revoke <code>` | `--json` | access | **yes** |
| `t3 environment name [name]` | `--reset` | `environmentName` | no |
| `t3 environment link [url]` | `--url`, `--pairing-code`, `--from <file\|->`, `--access read-only\|approval-required\|auto-accept-edits\|auto\|full-access` | linked environments | no (LAN/Tailscale/loopback ok) |
| `t3 environment list` / `unlink <id>` | `--json` | linked environments | no |
| `t3 browser setup` | – | host setup | no |
| `t3 project add <path>` / `remove <project>` / `rename <project> <title>` | add: `--title --track`; remove: `--force` | project record | no |
| `t3 thread list\|start\|send\|show\|configure` | start: `--title --generate-title --provider --model --option --worktree --branch --output-schema --wait --json`; configure: `--provider --model --option --json` | per-thread model | no |
| `t3 feedback [list]` | `--kind --subject --expected --actual --workaround`; needs `agentFeedback.mode=auto` | – | no |
| `t3 workflow start\|list\|show\|resume\|cancel\|signal\|withdraw\|questions\|hooks` | see §17 | workflows | no |
| `t3 workflow store list [prefix]\|set <key> <json>\|delete <key>` | – | workflow KV | no |
| `t3 up` | `--connect/--no-connect`, `--lan/--no-lan`, `--yes`, `--headless` | writes `service.env`, installs service | `--connect` |
| `t3 status` | `--json` | reads service/access settings | no |
| `t3 service install\|restart\|uninstall\|status\|protect` | install: `--allow-downgrade`; protect: `--undo --yes` | – | no |
| `t3 update [version]` | `--channel stable\|nightly\|preview`, `--allow-downgrade`, `--yes`, `--github-token` | – | no |
| `t3 install` / `t3 uninstall` | uninstall `--yes` | – | no |
| `t3 theme set <id\|path>\|clear\|show` | set: `--id` | `defaultTheme` | no |
| `t3 trace summary` | `--since`, `--limit` | – | no |
| `t3 doctor` | `--fix`, `--dry-run` | DB repair | no |
| `t3 policy show\|check <file>\|settings\|templates <dir>` | templates: `--policy` | policy | no |
| `t3 triage` | `--agent claude\|codex\|antigravity`, `--model` | – | no |
| `t3 connect [login\|link\|publish\|status\|unlink\|logout\|request status\|cancel]` | `--headless`, `--for <email>`, `--json`, link `--publish-only`, publish `--disable` | Connect | **yes** |

Auth scopes (`t3 pair --help`): `orchestration:read, orchestration:operate, settings:write, providers:manage, environment:maintain, preview:operate, diagnostics:read, terminal:read, terminal:operate, filesystem:read, filesystem:write, source-control:write, access:read, access:write, relay:read, relay:write, relay:configure`. `relay:configure` is not in the default set.

---

## 23. Source-control hosts, issue trackers, device hosts

- `sourceControlHosts.<kind>` is decoded by each host driver. GitHub and TanStack Source use `hostCredentialSettingsFields = {hosts: Record<host,{account?, enabled}>, tokens: Record<host, secret>, signIns: Record<host, secret>}` (`packages/source-control-core/src/shared/definition.ts:241-262`). GitCafe: `{token}`. Bitbucket: `{accessToken, email, apiToken}` (`packages/source-control-bitbucket/src/shared/definition.ts:73-90`).
- Host packages present: github, gitlab, azure-devops, bitbucket, forgejo, gitcafe, cursor-origin, tanstack-source (`packages/source-control-*`).
- Issue trackers (Linear, Jira): accounts and project bindings are in SQLite (`issue_tracker_accounts`, `issue_tracker_bindings`) with the credential in the secret store. They are configured through `IssueTrackerConnectInput {tracker, accountId?, addAccount?, token, fields}` and `IssueTrackerBindProjectInput` (`packages/contracts/src/issue.ts:715-735`), not through `settings.json`. GUI: source-control ("Issue trackers").
- Device hosts: §2.7.
- Scheduled tasks (prompt automations, webhooks) are **data** in the DB, edited on `/settings/scheduled-tasks` (see GUI inventory). Webhook "Hold while offline" is a T3 Connect feature (`docs/user/project-settings.md:70`).

## 24. What is meaningless without T3 Connect

| Item | Why |
|---|---|
| `requireConnectDeviceApproval` | Applies only to T3 Connect device keys (`S:1484`) |
| `guestSharingEnabled` | Guest links need the host linked to T3 Connect (`docs/user/guest-links.md:8`) |
| Access page: "T3 Connect", "Publish agent activity", "Hold webhooks while offline" | Connect relay features (`settingsSearch.ts` items `t3-connect`, `publish-agent-activity`, `hold-webhooks-while-offline`) |
| `t3 connect *`, `t3 up --connect`, `t3 auth connect-device *` | Connect CLI |
| Policy `limits.connect` | – |
| Relay/Clerk/hosted-app/cloudflared env vars | §19 |
| Auth scopes `relay:read/write/configure` | – |
| Mobile push and Live Activities | `docs/user/mobile-notifications.md:7` |

These are **not** Connect-dependent: `enablePreviewTunnel` (works on any remote route), `loadBalancing*`, linked environments, `environmentName`/`Icon`, pairing and sessions, Tailscale and LAN.

---

## 25. Flat checklist: every user-editable setting key (proposed "editable in the TUI" scope)

Internal or migration markers are tagged `[internal]`. Legacy aliases are tagged `[legacy]`.

### Server `settings.json` (99)
- [ ] addProjectBaseDirectory
- [ ] agentFeedback.mode
- [ ] automaticGitFetchInterval
- [ ] autoResumeLimitedThreads
- [ ] backgroundActivity.profile
- [ ] backgroundActivity.baseProfile
- [ ] backgroundActivity.overrides.automaticGitFetchInterval
- [ ] backgroundActivity.overrides.providerHealthRefreshInterval
- [ ] backgroundActivity.overrides.hostPowerMonitorActiveInterval
- [ ] backgroundActivity.overrides.hostPowerMonitorIdleInterval
- [ ] backgroundActivity.overrides.pauseWhenHostLocked
- [ ] backgroundActivity.overrides.pauseWhenHostLowPower
- [ ] backgroundActivity.overrides.pauseWhenClientLowPower
- [ ] backgroundActivity.overrides.pauseWhenOnBattery
- [ ] backgroundActivity.schemaVersion [internal]
- [ ] backgroundActivityProfile [legacy]
- [ ] backgroundCompactionEnabled
- [ ] branchNameInstructions
- [ ] branchNamePrefix
- [ ] branchNamingMode
- [ ] cloudSpeechCredentials.openai / .xai / .openrouter / .elevenlabs (secret)
- [ ] compactIdleThreads [legacy]
- [ ] continueThreadsAfterServerUpdate
- [ ] defaultAppearance (theme service)
- [ ] defaultAppearanceSetAt [internal]
- [ ] defaultAutoPull
- [ ] defaultModelSelection
- [ ] defaultProjectScripts
- [ ] defaultRuntimeMode
- [ ] defaultTheme (theme service)
- [ ] defaultThemeSetAt [internal]
- [ ] defaultThreadEnvMode
- [ ] deviceHosts
- [ ] deviceOnboardingCompleted [internal]
- [ ] disabledAgentMcpServers
- [ ] disabledSkills
- [ ] dismissedMcpSignIns
- [ ] easDeviceHosts
- [ ] enableAgentBrowserAccess
- [ ] enableAgentDeviceAccess
- [ ] enableDeviceSupport
- [ ] enablePreviewTunnel
- [ ] enableProviderUpdateChecks
- [ ] environmentIcon
- [ ] environmentName
- [ ] fallbackModelSelection
- [ ] fastWorktreeCheckout
- [ ] favorites
- [ ] ghqCloneLayout
- [ ] githubStarPromptDismissed [internal]
- [ ] guestSharingEnabled (Connect-only)
- [ ] hiddenThreadTags
- [ ] hideTaggedThreads
- [ ] idleCompaction
- [ ] keepAwakeWhileAgentsWork
- [ ] mcpGatewayEnabled
- [ ] mcpServers.<name>.{enabled, transport.{type, command, args, env[], url, headers[], oauth.{clientId, issuer, tokenEndpoint, clientSecret}}}
- [ ] newWorktreesStartFromOrigin
- [ ] observability.otlpTracesUrl / otlpMetricsUrl / otlpLogsUrl
- [ ] offeredSourceControlProviders.<kind>
- [ ] previousWorktreesDirectories [internal]
- [ ] projectAgentBrowserAccessOverrides [legacy]
- [ ] projectAutoPullOverrides [legacy]
- [ ] projectScriptOverrides [legacy]
- [ ] projectSettingsFolded [internal]
- [ ] projectSettingsOverrides.<projectId>.* (see Project overrides below)
- [ ] promptSuggestionsEnabled
- [ ] providerDisplayNamesMigrated [internal]
- [ ] providerHealthRefreshInterval
- [ ] providerInstances.<id>.* (see Provider instances below)
- [ ] providerModelPreferences.<instanceId>.hiddenModels / .modelOrder
- [ ] pullRequestMergeMethod
- [ ] removeAgentCreditsOnMerge
- [ ] requireConnectDeviceApproval (Connect-only)
- [ ] responseStreamingMode
- [ ] reviewGuideInstructions
- [ ] reviewGuideModelSelection
- [ ] reviewGuidesEnabled
- [ ] secretProviders.<id>.{kind, label, config.account}
- [ ] sidebarAutoSettleAfterDays
- [ ] sidebarAutoSettleKeepPullRequests
- [ ] sidebarAutoSettleOnMerge
- [ ] simlockDeviceHosts
- [ ] simlockDeviceHostsEnabled
- [ ] snoozeLimitedThreads
- [ ] snoozePresets
- [ ] sourceControlHosts.<kind>.{hosts, tokens, signIns, token, accessToken, email, apiToken}
- [ ] sourceControlWriterModelSelection
- [ ] sourceControlWritingStyle.mode / .customInstructions / .followChangeRequestTemplates
- [ ] speechAcceleration
- [ ] speechModelId
- [ ] speechModelUnloadTimeout
- [ ] speechPostProcessingModelSelection
- [ ] speechProjectCustomWords
- [ ] storageCleanup.worktreeKeepWhen / worktreeAfterDays / worktreeSettledAfterDays / worktreeOnMerge / worktreeOnDelete / worktreeUnchanged / browserArtifactsAfterDays / logsAfterDays
- [ ] textGenerationModelSelection.{instanceId, model, options}
- [ ] textGenerators.<id>.{kind, label, baseUrl, apiKey, enabled}
- [ ] threadGroupsEnabled
- [ ] threadTitleInstructions
- [ ] usageHistoryRetentionDays
- [ ] usageLimitSources.<id>.{kind, label, url, managementKey, enabled}
- [ ] usageModelAliases.<model>
- [ ] usageModelFilter.{include, exclude}
- [ ] usagePriceOverrides.<model>.{inputCostPerMillionTokens, outputCostPerMillionTokens, cacheReadCostPerMillionTokens, cacheWriteCostPerMillionTokens}
- [ ] workflowsEnabled
- [ ] workflowSkippedRunsKept
- [ ] worktreeCleanup (mode off/custom + 6 rules)
- [ ] worktreesDirectory
- [ ] worktreeSubmodules

### Project overrides (`projectSettingsOverrides.<projectId>.*`, 30)
- [ ] worktreeCleanup
- [ ] defaultModelSelection
- [ ] defaultRuntimeMode
- [ ] defaultThreadEnvMode
- [ ] newWorktreesStartFromOrigin
- [ ] worktreeSubmodules
- [ ] defaultAutoPull
- [ ] defaultProjectScripts
- [ ] enableAgentBrowserAccess
- [ ] enableAgentDeviceAccess
- [ ] textGenerationModelSelection
- [ ] threadTitleInstructions
- [ ] sourceControlWriterModelSelection
- [ ] reviewGuideModelSelection
- [ ] reviewGuideInstructions
- [ ] sourceControlWritingStyle
- [ ] removeAgentCreditsOnMerge
- [ ] branchNamingMode
- [ ] branchNamePrefix
- [ ] branchNameInstructions
- [ ] pullRequestMergeMethod
- [ ] sidebarAutoSettleOnMerge
- [ ] sidebarAutoSettleAfterDays
- [ ] sidebarAutoSettleKeepPullRequests
- [ ] continueThreadsAfterServerUpdate
- [ ] responseStreamingMode
- [ ] speechProjectCustomWords
- [ ] mcpServers.<name>.{enabled, transport?}
- [ ] disabledSkills.<name>
- [ ] providerInstances.<id>.enabled

### Project record (11)
- [ ] title
- [ ] workspaceRoot
- [ ] defaultModelSelection
- [ ] autoPull
- [ ] projectIcon
- [ ] faviconPath
- [ ] defaultThreadEnvMode
- [ ] scripts[] ({id, name, command, icon, runOnWorktreeCreate, runOnSettle, stopOnSettle, async, previewUrl, autoOpenPreview})
- [ ] trackedFolders[]
- [ ] pinned
- [ ] archived

### `t3.json` (8 + script fields; file-only, edited in repo)
- [ ] $schema
- [ ] iconPath
- [ ] defaultThreadEnvMode
- [ ] worktreeSubmodules
- [ ] ignoreRepositories
- [ ] worktreeLayout.create / .remove
- [ ] worktreeSparsePatternsPath
- [ ] scripts[].{name, command, icon, runOnWorktreeCreate, runOnSettle, stopOnSettle, async, previewUrl, autoOpenPreview}

### Provider instances (`providerInstances.<id>`)
- [ ] driver
- [ ] displayName
- [ ] accentColor
- [ ] enabled
- [ ] usageAccess
- [ ] environment[].{name, value|secret, sensitive}
- [ ] config.customModels[].{slug, name, capabilities}
- [ ] codex: config.setupMode / binaryPath / homePath / shadowHomePath / launchArgs
- [ ] claudeAgent: config.binaryPath / homePath / autoCompactWindow / idleCompaction / launchArgs
- [ ] antigravity: config.authMethod / apiKey / gcpProject / gcpLocation / binaryPath
- [ ] cursor (Grok Build): config.binaryPath / apiEndpoint (hidden)
- [ ] fx / kiro / muse: config.binaryPath
- [ ] pi: config.binaryPath / launchArgs
- [ ] opencode: config.binaryPath / serverUrl / serverPassword
- [ ] acpRegistry: config.source / agentId / commandPath / commandArgs / authMethodId / distribution

### Client settings (93, per device)
- [ ] notificationMode
- [ ] inAppNotificationsEnabled
- [ ] diffColorScheme
- [ ] chatWidth
- [ ] htmlPreviewWidth
- [ ] usageLimitsShowUsed
- [ ] effortDisplay
- [ ] loadBalancingEnabled
- [ ] loadBalancingWeights
- [ ] appearanceContrast
- [ ] panelAnimationDurationMs
- [ ] browserDefaultViewport
- [ ] browserDefaultZoomFactor
- [ ] browserDefaultAppearance
- [ ] browserRecordingFrameRate
- [ ] browserRecordingShowKeyPresses
- [ ] browserRecordingShowMousePresses
- [ ] browserLinkTarget
- [ ] browserSearchEngine
- [ ] browserCustomSearchUrl
- [ ] browserAutoShowFloatingPreview
- [ ] browserProfiles
- [ ] browserDefaultProfileId
- [ ] confirmQuit
- [ ] confirmThreadArchive
- [ ] confirmTerminalClose
- [ ] confirmThreadDelete
- [ ] confirmThreadUnpin
- [ ] diffFilesCollapsed
- [ ] diffIgnoreWhitespace
- [ ] diffLayout
- [ ] environmentIdentificationMode
- [ ] glassOpacity
- [ ] fontSizeInterface
- [ ] fontSizePrompt
- [ ] fontSizeCode
- [ ] fontSizeTerminal
- [ ] fontFamilyCode
- [ ] fontFamilyComposer
- [ ] fontFamilySans
- [ ] fontFamilyTerminal
- [ ] fontSmoothing
- [ ] onboardingCompletedAt [internal]
- [ ] githubStarPromptDismissed [internal]
- [ ] persistComposerContextStrip
- [ ] favorites [mirror]
- [ ] providerModelPreferences [mirror]
- [ ] pullRequestMergeMethodOverrides
- [ ] pullRequestLinksOpenInApp
- [ ] composerRichTextEnabled
- [ ] sendShortcut
- [ ] followUpBehavior
- [ ] sideThreadOpenTarget
- [ ] proactivePanelsEnabled
- [ ] showSkillsInSlashMenu
- [ ] boringSidebarEnabled
- [ ] boringSidebarMultilineRows
- [ ] threadPopoutWindowsEnabled
- [ ] toolCallVisibility
- [ ] screenReaderAnnouncements
- [ ] screenReaderWindowTitle
- [ ] threadDetailsUsageEnabled [legacy]
- [ ] threadDetailsItems
- [ ] threadDetailsOrder
- [ ] sidebarRowLayout
- [ ] sidebarWorkingShelfEnabled
- [ ] sidebarProjectGroupingMode
- [ ] sidebarProjectGroupingOverrides
- [ ] sidebarProjectSortOrder
- [ ] sidebarThreadSortOrder
- [ ] timestampFormat
- [ ] voiceMicrophone [legacy]
- [ ] voiceMicrophones
- [ ] voiceShortcutMode
- [ ] readAloud.{provider, environmentId, model, voice, speed, language, skipCodeBlocks, backgroundPlayback}
- [ ] speechLanguage
- [ ] speechTranslateToEnglish
- [ ] speechCustomWords
- [ ] speechSilenceFiltering
- [ ] speechStreaming
- [ ] speechRemoveFillerWords
- [ ] speechPostProcessingPrompt.{mode, customInstructions}
- [ ] speechCorrectionWord
- [ ] language
- [ ] snapShotEnabled
- [ ] snapShotIncludeAccessibility
- [ ] snapShotShortcut
- [ ] snapShotPlaySound
- [ ] snapShotSound
- [ ] snapShotFlash
- [ ] snapShotAnimations
- [ ] wordWrap
- [ ] mathRenderingEnabled

### Per-device extras outside ClientSettings
- [ ] theme (id)
- [ ] theme-appearance-mode
- [ ] theme-follow-system
- [ ] theme-halves (light/dark pairing)
- [ ] custom themes (palette + css + background)
- [ ] typography-advanced (separate fonts)
- [ ] hidden-navigation-entries
- [ ] usage-page-preferences

### Desktop app settings (14; Electron-specific)
- [ ] customFrontend
- [ ] localEnvironmentEnabled
- [ ] linuxPasswordStore
- [ ] mainWindowBounds
- [ ] mainWindowMaximized
- [ ] serverExposureMode
- [ ] tailscaleServeEnabled
- [ ] tailscaleServePort
- [ ] updateChannel
- [ ] updateChannelConfiguredByUser
- [ ] wslBackendEnabled
- [ ] wslMode
- [ ] wslDistro
- [ ] wslOnly

### Keybindings
- [ ] keybindings[].{key, command (94 ids + script.<id>.run), when (17 identifiers)}

### Themes (server)
- [ ] published theme files themes/<id>.json (+image)
- [ ] defaultTheme / defaultAppearance via `theme set|clear`

### Workflows
- [ ] workflowsEnabled
- [ ] workflowSkippedRunsKept
- [ ] definitions dir (T3CODE_WORKFLOWS)
- [ ] workflow store keys (set/delete)

### Managed policy (admin file; TUI would show it read-only)
- [ ] schemaVersion
- [ ] organization
- [ ] supportUrl
- [ ] settings.<path>.{value, locked}
- [ ] limits.maxRuntimeMode
- [ ] limits.clients
- [ ] limits.connect
- [ ] limits.webhookTasks
- [ ] limits.telemetry
- [ ] limits.browserCookieImport
- [ ] limits.previewTunnel
- [ ] limits.worktreeLayoutCommands
- [ ] limits.linkedEnvironments
- [ ] limits.providers.allowedDrivers
- [ ] limits.providers.instances.<driver>.{locked, environment, binaryPath, launchArgs}
- [ ] limits.updates.{mode, feedUrl, allowNightly}

### Runtime env / service.env (restart-only)
- [ ] T3CODE_HOME
- [ ] T3CODE_MODE
- [ ] T3CODE_PORT
- [ ] T3CODE_HOST
- [ ] T3CODE_LAN
- [ ] T3CODE_NO_BROWSER
- [ ] T3CODE_AUTO_BOOTSTRAP_PROJECT_FROM_CWD
- [ ] T3CODE_LOG_LEVEL
- [ ] T3CODE_LOG_WS_EVENTS
- [ ] T3CODE_TAILSCALE_SERVE
- [ ] T3CODE_TAILSCALE_SERVE_PORT
- [ ] T3CODE_TRACE_* (6)
- [ ] T3CODE_OTLP_* (6)
- [ ] T3CODE_OTEL_SDK_DISABLED
- [ ] T3CODE_TELEMETRY_ENABLED
- [ ] T3CODE_TERMINAL_SHELL
- [ ] T3CODE_<DRIVER>_PROBE_TIMEOUT_MS (11)
- [ ] T3CODE_CODEX_LAUNCH_ARGS
- [ ] T3CODE_CONTEXT_HANDOFF_TOKEN_CAP
- [ ] T3CODE_WORKFLOWS
- [ ] T3CODE_FEATURE_FLAGS (secret_providers, tanstack_source, github_app_client_id)
- [ ] T3CODE_SERVER_BROWSER_SANDBOX
- [ ] T3CODE_PORT_DISCOVERY
- [ ] T3CODE_MCP_WEBHOOK_ALLOWED_HOSTS
- [ ] T3CODE_HOST_ID
- [ ] T3CODE_ENVIRONMENT_LABEL
- [ ] T3CODE_ENVIRONMENT_MACHINE_KIND
- [ ] T3CODE_BITBUCKET_* (4)
- [ ] T3CODE_LINEAR_API_URL
- [ ] OP_SERVICE_ACCOUNT_TOKEN | OP_CONNECT_HOST + OP_CONNECT_TOKEN

### Non-settings.json server state that is user-configured
- [ ] issue tracker accounts + project bindings (DB)
- [ ] linked environments (`t3 environment link`)
- [ ] pairing tokens / sessions (`t3 auth`)
- [ ] scheduled tasks (DB)
- [ ] source-control sign-ins

---

### UNVERIFIED summary
- No `/settings/*` editor was found for `hiddenThreadTags`, `hideTaggedThreads`, `usageHistoryRetentionDays`, `usageModelFilter` or `disabledSkills` by grepping `apps/web/src`. The first two may be toggled outside settings pages; `disabledSkills` may be toggled through a differently named Tools control.
- Whether the root `t3.json` is file-watched, as opposed to re-read on demand.
- The storage table for linked environments (peer links), and whether `linuxPasswordStore` has a UI.
- The exact meaning of `T3CODE_PROTECT`. (`T3CODE_CLAUDE_CLI` was resolved by the verifier: it is an internal process marker.)
- Where per-device voice transcription destination grants are stored.

## Verification

Adversarial re-check done 2026-12-14 against `/tmp/t3code-research/repo` (tag `v0.1.16`) and the installed `t3` v0.1.16 (`t3 --help`, `t3 pair --help`, `t3 policy settings`; read-only commands). Only key names were looked at in `~/.t3/userdata/keybindings.json`, and no values were recorded.

**Claims checked (26):**

| # | Claim | Result |
|---|---|---|
| 1 | `ServerSettings` has 99 top-level keys (`S:1454-1732`) | Confirmed (99 two-space-indented keys) |
| 2 | 112 dot-paths in `t3 policy settings` | **Corrected** to 117. They span 93 top-level keys; the 6 not manageable are `compactIdleThreads`, `observability`, `projectSettingsOverrides`, `projectAgentBrowserAccessOverrides`, `projectAutoPullOverrides` and `projectScriptOverrides`, which matches the ✗ marks in §2 |
| 3 | Spot-checked defaults (`defaultRuntimeMode`, `responseStreamingMode`, `sidebarAutoSettleAfterDays`, `branchNamingMode`, `workflowSkippedRunsKept`, `usageHistoryRetentionDays`, `enablePreviewTunnel`, `mcpGatewayEnabled`, `newWorktreesStartFromOrigin`, `worktreeCleanup`, `worktreeSubmodules`) | All match the CLI's compiled defaults |
| 4 | 29 project-overridable keys + `providerInstances` (`S:1249-1279`) | Confirmed; the list matches exactly |
| 5 | 5 nullable project overrides | Confirmed (`S:1340-1347`) |
| 6 | Inheritance order project → environment → `t3.json` → default | Confirmed (`docs/user/project-settings.md:11`) |
| 7 | `ClientSettingsSchema` has 93 keys | Confirmed |
| 8 | Client settings storage: desktop `client-settings.json`, web `localStorage["t3code:client-settings:v1"]` | Confirmed (`DesktopEnvironment.ts:203`; `clientPersistenceStorage.ts:5`) |
| 9 | Desktop settings have 14 fields | Confirmed (`DesktopAppSettings.ts:105-120`) |
| 10 | Provider instance envelope has 7 fields | Confirmed (`providerInstance.ts:79-87`) |
| 11 | `grok` driver always disabled | Confirmed (`S:2016,2032`) |
| 12 | `t3.json`: 8 top-level keys, 9 per-script keys, ≤50 scripts | Confirmed (`t3ProjectFile.ts:14,26-155`) |
| 13 | MCP reserved names "`t3` and `t3-code-direct`" | **Corrected** to `t3-code` and `t3-code-direct` |
| 14 | Keybindings: 94 static commands; 96 default rules; ≤256 rules; 6 unbound commands | Confirmed (94 after expanding spreads; 78 literal + 18 generated jump rules = 96; `MAX_KEYBINDINGS_COUNT = 256`; the unbound set matches exactly). The live host file has 96 entries |
| 15 | Keybindings file watched (hot) | Not re-checked line by line; `keybindings.ts` has late-default migration logic (`:107,484`) |
| 16 | Settings file is watched (hot reload) | Confirmed (`serverSettings.ts:1614-1615`) |
| 17 | Theme defaults excluded from client patches | Confirmed (`S:2395-2398`, `ClientServerSettingsPatch`) |
| 18 | Patch scope rules (`providers:manage`, `access:write` for `requireConnectDeviceApproval`/`enablePreviewTunnel`, `orchestration:operate` with project scripts) | Confirmed (`S:2411-2456`) |
| 19 | Managed policy document fields; `limits` has 11 keys | Confirmed (`managedPolicy.ts:73-93,132-139`) |
| 20 | Feature flags: exactly 3, read once at start | Confirmed (`FeatureFlags.ts:8-19`) |
| 21 | Only secret-provider kind is 1Password | Confirmed (`secret-provider-definitions/src/registry.ts`) |
| 22 | `T3CODE_CLAUDE_CLI` = Claude binary override (UNVERIFIED) | **Corrected**: it is an internal marker env var |
| 23 | `T3CODE_TERMINAL_SHELL` (`Manager.ts:3486`); probe timeout vars (`install.md:107-120`) | Confirmed. The docs list probe vars for CODEX, CLAUDE, CURSOR, ANTIGRAVITY, KIRO, FX, PI, MUSE and OPENCODE; ACP_REGISTRY/OTHER were not in the lines checked (UNVERIFIED) |
| 24 | 22 top-level CLI subcommands | Confirmed (23 including `help`) |
| 25 | `t3 pair --scope` has 17 choices; `relay:configure` not in the default set | Confirmed |
| 26 | Linked-environment storage "UNVERIFIED table" | **Filled**: `peer_environment_links` (migration 070) |

**Corrections made:** #2, #13, #22, #26 (in place).

**Residual doubts:**
- Per-key types and defaults in §2 and §12 were spot-checked (about 12 keys), not exhaustively.
- §13 (≈72 `localStorage` keys) and §19's repo-wide env-var frequency were not recounted.
- Whether the `t3.json` root file is watched is still UNVERIFIED.
- `docs/user/secrets.md:5` says only that Settings → Secrets "is in preview". The gating comes from code: `hasFeatureFlag(…, "secretProviders")` in web settings components, e.g. `CloudVoiceConfiguration.tsx:203`.
- Missing area (noted, not filled): per-thread settings (`thread.runtime-mode.set`, `thread.interaction-mode.set`, `thread.model-selection.set`, `thread.tool-overrides.set`, `thread.auto-settle.set`) are orchestration commands, not settings, but the TUI must edit them too. They are listed in `01-t3-server-core.md` §3.2.
