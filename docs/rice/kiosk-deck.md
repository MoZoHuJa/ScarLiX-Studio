# Kiosk deck editor (Milestone Z1)

Status: **implemented in code 2026-12-28** (core `kiosk.rs`, Kiosk
Deck GUI section, deterministic Dekko export). Live behaviour with a
real phone on hugox is not verified yet; that is the closing gate.

Prepared 2026-12-28 from the PhoneBox/Dekko analysis in
`workspace/research_notes/scarlix-studio-modern/phonebox-dekko-kiosk.md`
and the Dekko format check recorded in
`docs/adapters/dekko-verification.md`.

## English

### Purpose

Z1 adds an editor for turning a phone or tablet into a small,
single-purpose control deck for the desktop: shortcut tiles, controls,
music, tasks, and a standby clock/meeting view. It extends the rice
model with an external-device surface instead of inventing a second,
unrelated configuration.

The first target is an **export to Dekko/PhoneBox**. Dekko is a curated
set of pages ("deck") running on the separate PhoneBox runtime; it is
not itself a kiosk operating system or a plugin platform. Studio takes
the useful division of labour from that design:

```text
Studio rice model
  -> generated Dekko configuration (local file export)
  -> Dekko helper / PhoneBox runtime
  -> phone or tablet panel
```

Studio does **not** become the runtime. In Z1 Studio runs no server,
opens no LAN listener, pairs no device, and installs neither PhoneBox
nor Dekko. Pairing, transport security, and device revocation remain
PhoneBox's job.

### Planned model

The rice model gains an optional kiosk-deck layer, so existing rices
round-trip unchanged:

- **`DeviceProfile`** — phone portrait, phone landscape, or tablet;
  aspect ratio, safe area (notch), touch-target size, and OLED
  behaviour (black background, pixel shift, dimming).
- **`DeckPage`** — one task per screen. Templates: Shortcuts,
  Controls, Standby, Music, Tasks, Agents, plus a custom tile grid.
  Pages declare their spatial neighbours (for example Tasks left,
  Music right, Controls from the top, Standby from the bottom), so
  navigation is learned by direction.
- **`TileAction`** — a registered action ID and type (open app, URL,
  path, keys, media, system action, or a local user command), with
  tap/hold semantics and an explicit confirmation requirement.
  Tap is the likely action; hold is the stronger or secondary one
  (close app, stop command). Irreversible actions require a second
  tap or a hold; that requirement is a property of the action in the
  model, not ad-hoc page code.
- **Time modes** — lock leads to Standby, inactivity leads to Standby
  and then to a dark night clock, music playback can surface the
  Music page, and a waiting agent can surface a pill. Burn-in
  protection (pixel shift, dimming) is part of the mode definition.
- **Theme from the rice** — palette, wallpaper, and glass tokens are
  projected into the deck, so changing the rice re-colours the phone.
  Wallpaper dimming follows readability, not a fixed opacity.

Action contracts depend on the widget-SDK work (Milestone W); the
canvas (S) and glass tokens (T) are preview inputs, not prerequisites
for Z1.

### Planned editor

- The device appears on the canvas as another "monitor", with
  portrait, landscape, and tablet-split previews (two pages side by
  side on a wide enough tablet).
- Drag tiles between grid, dock, and extra pages; the editor enforces
  the target's caps while editing instead of failing at export.
- Demo mode renders the deck with a fictitious computer and sample
  data, so a layout can be judged without a phone and without real
  tasks, meetings, or commands.
- Validation ("check") reports a named problem and its location in
  plain language. A bad model is refused, never silently repaired.
- A dry-run diff shows exactly what an export would change before
  anything is written; the previous export is kept as a backup and
  rollback is restoring it.
- A capability matrix states per target what is supported, partial,
  unsupported, or unknown, with the degradation named. In particular
  the editor must say that **niri is unverified upstream** for Dekko,
  that key sending on Linux needs a tool such as `ydotool`/`wtype`,
  and that some desktops need extra components. Nothing degrades
  silently.

### Export rules

- The export is a deterministic local file (Dekko `config.json`) plus
  written instructions, written to a directory the user chooses.
  Studio installs nothing and opens no port.
- The export pins the target versions it was generated for
  (PhoneBox **0.13**; see the verification doc). A version mismatch
  is a hard refusal, not a best-effort write.
- **Commands stay local.** A `run` command exists only in the local
  model. It may enter the local export file — which is meant for the
  same PC — only after the user explicitly confirms that individual
  command, with its literal text shown. An unconfirmed command stops
  the export and names the tile; it is never exported quietly and
  never silently dropped or rewritten. The device itself only ever
  sends a tile ID and a gesture; it never receives the command.
- **A shared rice is redacted.** It carries a tile's name and action
  type, never the command text, tokens, or private paths. On import,
  the recipient must confirm or replace each command themselves;
  importing a rice never imports a runnable command silently.
- No arbitrary JavaScript/HTML, no post-apply scripts, and no
  third-party add-on payloads travel with a deck. Extension goes
  through declared action IDs and the widget SDK, not code in the
  panel.
- Destructive actions (kill, lock, sleep, screen recording) are
  visually distinct in the editor and require hold or confirmation
  on the device. Physical touch of the phone is effectively control
  of the deck, and the editor must say so plainly.

### Privacy manifest

Every page carries a privacy manifest shown in the editor before
export:

- what the device will display (tile names and running state, task
  and meeting titles, track and cover art, microphone/camera state,
  agent sessions and limits);
- what leaves the home network, and only when (for example song
  lyrics fetched while the Music page is open), with each such flow
  opt-in and named;
- what is never shown on the device: tokens, command text, meeting
  links, note paths, and service-internal IDs.

Sensitive pages are opt-in. Tasks, Agents, and a Standby page showing
meetings are hidden by default while the PC is locked, because a
standby screen is readable by anyone walking past; showing them is a
deliberate choice, not the default.

### Gate before Z1 can close

1. **Export security audit** — an automated check that the exported
   file contains no token and no unconfirmed command, and that an
   invalid model is refused rather than repaired.
2. **Live verification with a real phone** on hugox (niri + Noctalia):
   pairing, tap/hold, Standby on lock, theme taken from the rice,
   and device revocation. Each function is recorded as verified or
   unverified; niri support is unverified upstream, so this gate is
   where that question gets an honest answer.
3. **Owner's visual verdict** of the editor in a maximized window
   (a screenshot is not enough), and a decision on whether a Z2 —
   Studio's own companion runtime with pairing and per-action PIN —
   is needed at all, or whether export to PhoneBox is enough.

### Out of scope for Z1

Studio's own LAN server or pairing, iOS/Android apps, screen
mirroring, arbitrary JS/HTML on the device, an MCP server for the
deck, and automatic installation of PhoneBox or Dekko.

## Slovenské zhrnutie

Milestone Z1 je **implementovaný v kóde** (core, GUI sekcia Kiosk Deck, export); živé overenie s reálnym telefónom zatiaľ chýba. Pôvodný návrh: — editor kiosk
decku pre telefón alebo tablet, ktorý rozšíri rice model o externé
zariadenie: profily zariadení (telefón na výšku/šírku, tablet s dvoma
stránkami vedľa seba), stránky ako režimy (Shortcuts, Controls,
Standby, Music, Tasks, Agents), dlaždice s tap/hold akciami a
potvrdením nevratných akcií, časové režimy (zámok → Standby,
nečinnosť → Standby → stmavnutie, ochrana proti vypáleniu OLED) a
tému odvodenú z rice, takže zmena rice prefarbí aj telefón.

Prvým cieľom je **export do Dekko/PhoneBoxu**, nie vlastný runtime:
Studio v Z1 nebeží ako server, neotvára žiadny LAN poslucháč, nepáruje
zariadenia a nič neinštaluje; párovanie, TLS a revokáciu rieši
PhoneBox. Export je deterministický lokálny súbor s dry-run diffom,
zálohou a rollbackom a s pripnutou verziou cieľa (PhoneBox 0.13);
nesúlad verzií je tvrdé odmietnutie.

Bezpečnostné pravidlá: príkazy existujú len lokálne a do exportu sa
dostanú len po explicitnom potvrdení každého z nich s náhľadom
doslovného znenia; nepotvrdený príkaz export zastaví. Zdieľaný rice je
redigovaný — nesie len názov a typ akcie, príkaz si prijímateľ musí
potvrdiť alebo nahradiť sám, nikdy sa neimportuje potichu. Zariadenie
posiela len ID dlaždice a gesto. Každá stránka má privacy manifest
(čo zariadenie uvidí, čo odchádza von a čo je opt-in); citlivé stránky
sú opt-in a v Standby pri zamknutom PC defaultne skryté. Editor
čestne ukazuje degradáciu cieľa vrátane toho, že niri je upstream
neoverené.

Gate pred uzavretím Z1: bezpečnostný audit exportu (žiadny token ani
nepotvrdený príkaz v exportovanom súbore), live overenie na hugox
s reálnym telefónom (párovanie, tap/hold, Standby pri zámku, téma
z rice, revokácia) a vizuálny verdikt editora v maximizovanom okne
plus rozhodnutie, či vôbec treba Z2 s vlastným companion runtime.
Mimo rozsahu Z1: vlastný LAN server/párovanie, mobilné appky, screen
mirroring, ľubovoľný JS/HTML na zariadení, MCP server a automatická
inštalácia PhoneBoxu/Dekka.
