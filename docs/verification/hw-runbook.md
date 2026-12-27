# Bod 3 — runbook živého overenia na HW (hugox)

Pripravené 2026-12-27. Offline overenia prebehli bez session
(pozri koniec); kroky nižšie robí Morena vo vlastnej session
(Tatox, niri + Noctalia), jeden po druhom, každý s návratom späť.
Nič sa neaplikuje automaticky. Pri každom kroku nahlás:
OK / chyba + presné znenie hlášky alebo screenshot.

Predpoklady: Studio beží z `/tmp/scarlix-studio` (po reboote
treba binárku nainštalovať znova), projekt Midnight otvorený.
Pred začiatkom si zálohuj konfigurácie:

```bash
cp -a ~/.config/noctalia ~/.config/noctalia.zaloha-bod3
cp -a ~/.config/niri ~/.config/niri.zaloha-bod3
```

## 1. Noctalia paleta — apply / revert

1. V Studiu: Adaptéry → Noctalia → export palety Midnight
   (variant both) do zvoleného adresára. Skontroluj diff v pláne.
2. Apply. Očakávané: `~/.config/noctalia/palettes/Midnight.json`
   existuje a Noctalia sa prefarbi (hot-reload), bez reštartu.
3. Návrat: v Studiu Undo transakcie, prípadne
   `rm ~/.config/noctalia/palettes/Midnight.json` a obnova zo zálohy.
4. Nahlás: prefarbil sa bar/launcher? ostali čitateľné texty?

Offline overené: `noctalia theme --theme-json Midnight.json --both`
exit 0 na Noctalia 5.8.0.

## 2. Noctalia plugin — scaffold, lint, zapnutie

1. Widget a plugin → export scaffoldu example-plugin do adresára.
2. V termináli: `noctalia plugins lint <adresar>` —
   očakávané `0 errors, 0 warnings` (offline overené).
3. Plugin nainštaluj/zapni podľa Noctalia UI. Očakávané: widget sa
   objaví, žiadna chyba v logu Noctalie. Scaffold je inertný text,
   Studio ho nikdy nespúšťa.
4. Návrat: plugin vypni/odstráň v Noctalia UI.
5. Nahlás: zobrazil sa widget? chyby v logu?

## 3. Desktop režimy Gaming / Focus / Presentation

1. Režimy desktopu → vyber Gaming → najprv Dry-run, prečítaj plán.
2. Enter s potvrdením. Očakávané: overlay
   `scarlix-overlay.kdl` sa zapíše (include riadok v niri configu
   musí existovať: `include optional=true "scarlix-overlay.kdl"`),
   medzery/animácie sa zmenia podľa plánu. Notifikácie a viditeľnosť
   shellu sú zatiaľ intent `unknown` — plán ich uvádza ako
   nevykonané, to nie je chyba.
3. Leave. Očakávané: overlay sa vyprázdni, pôvodný stav späť.
4. Zopakuj pre Focus a Presentation. Žiadny proces sa nezastavuje
   bez samostatného potvrdenia per PID; SIGKILL sa nikdy neposiela.
5. Nahlás: zmenil sa vzhľad? vrátil sa po Leave presne?

## 4. Display Deck — live apply (úprimný stav)

Display Deck zatiaľ **nemení reálne displeje**: APPLY validuje plán,
predvedie auto-revert guard a ukáže export (KDL + `niri msg output`
argv). Živé zistenie výstupov (`niri msg outputs` JSON) nie je
overené bez živej inštancie.

1. Display Deck → skontroluj canvas, posuň monitor, zmeň scale.
2. Apply. Očakávané: diff + riziko, guard s odpočtom, export text.
   Displej sa nezmení — to je očakávané, nie chyba.
3. V termináli spusti `niri msg outputs` a pošli výstup Muse —
   podľa neho sa zapojí skutočný guarded apply.
4. Nahlás: výstup `niri msg outputs`, správanie guardu.

## 5. Vlastný Quickshell shell so živými widgetmi

1. Shell / Rice → export rice s vlastným shellom do adresára.
2. Spusti vedľa Noctalie: `qs -p <export>/quickshell/scarlix`
   (presnú cestu ukáže export plán). Očakávané: bar s pilulkami,
   hodiny tikajú, CPU/RAM/sieť/hlasitosť ukazujú živé hodnoty,
   batéria skrytá (desktop). Počasie je label, kým ho nezapneš
   opt-in so súradnicami.
3. Návrat: Ctrl+C v termináli, kde qs beží.
4. Nahlás: hodnoty sa hýbu? chyby v termináli? vzhľad?

Offline overené: generovaný `shell.qml` (412 riadkov) prešiel
`qmllint` exit 0 (len známe PanelWindow warningy).

## 6. GPUI prototyp — layer-shell bar

```bash
~/scarlix-studio/prototypes/gpui-shell/target/release/scarlix-gpui-shell-prototype
```

(cesta pod muse-dev účtom; ak bežíš ako Tatox, skopíruj binárku
do `/tmp/` alebo spusti s plnou cestou, ak sú práva.)

1. Očakávané: top bar ako layer-shell nad plochou, workspace
   indikátory 1–5 (klik prepína lokálny stav), živé hodiny,
   CPU/RAM/sieť chipy. Exclusive zone nemá prekrývať Noctalia bar
   tak, aby sa nedalo klikať.
2. Návrat: Ctrl+C / zavri proces.
3. Nahlás: vykreslil sa na Vega 11? plynulosť, prekrývanie,
   reakcia na kliky. Ak layer-shell zlyhá, skús `--window`.

Offline overené: `--self-test` OK, živé dáta CPU/RAM 27 %/
sieť enp46s0, batéria None (správne pre desktop).

## 7. Hyprland Lua modul v session

1. Shell / Rice → cieľ Hyprland → export. Vznikne
   `hyprland/scarlix-studio.lua`.
2. Skopíruj modul do `~/.config/hypr/` a do `hyprland.lua` pridaj
   jeden riadok: `pcall(require, "scarlix-studio")`.
3. Pred session over: `Hyprland --verify-config` —
   očakávané `config ok` (offline overené na 0.57.2).
4. Odhlás sa a prihlás do Hyprland session. Očakávané: dekorácie,
   blur, animácie, keybindy a rules podľa rice, gaming preset
   ak bol zapnutý.
5. Návrat: odstráň include riadok a modul, späť do niri session.
6. Nahlás: bindy/rules/blur fungujú? konflikty s tvojimi bindmi?

## 8. COSMIC import témy

1. Shell / Rice → cieľ COSMIC → export `cosmic/scarlix-theme.ron`.
2. V COSMIC session: Settings → Desktop → Appearance → Import,
   vyber `.ron`. Očakávané: vznikne bundle bez aktivácie, aktuálny
   vzhľad sa zachová.
3. Aktivuj bundle klikom. Očakávané: farby Midnight, spacing a
   rohy podľa tokenov. Pozor: `cosmic-settings appearance import`
   z CLI aplikuje okamžite — použi GUI import.
4. Návrat: v Appearance vyber pôvodnú tému.
5. Nahlás: import prešiel? vzhľad po aktivácii?

## 9. Registry sekcia a AI endpoint / keyring

Registry:
1. Registry → pridaj lokálny zdroj (adresár s `index.json`) alebo
   HTTPS index. Nič sa nesťahuje automaticky; sieť len po
   schválení.
2. Inštalácia položky: očakávané overenie podpisu a SHA-256 pinu
   pred zápisom, transakčný apply s undo. Zlý podpis/hash =
   tvrdé odmietnutie, nič sa nezapíše. Verejná registry zatiaľ
   neexistuje — overuje sa UI a lokálny zdroj.
3. Nahlás: sekcia sa renderuje, hlášky pri zlom zdroji?

AI / keyring (v desktop session, nie cez SSH):
1. AI asistent → profil lokálneho servera (llama.cpp :8080 /
   Ollama :11434 / LM Studio :1234) alebo cloud HTTPS opt-in.
2. Ulož API kľúč do credential store. Očakávané: uloží sa cez
   Secret Service (gnome-keyring), UI ukáže len existenciu,
   kľúč sa nikdy nezobrazí. Cez SSH muse-dev keyring roundtrip
   zlyhal štruktúrovane — v session má prejsť.
3. Health check. Očakávané: zoznam modelov a latencia; bez
   bežiaceho servera zrozumiteľná chyba, nie pád.
4. Návrat: kľúč zmaž v UI.
5. Nahlás: keyring uloženie/zmazanie, health check výsledok.

## Offline overenia 2026-12-27 (hugox, bez session)

- Verzie: Noctalia 5.8.0, niri 26.04, Hyprland 0.57.2,
  quickshell/qs, cosmic-settings, secret-tool, luac prítomné.
- Paleta: dump + `noctalia theme --theme-json --both` exit 0.
- Plugin scaffold: dump + `noctalia plugins lint` 0/0.
- Hyprland modul: `luac -p` OK, `Hyprland --verify-config`
  s `pcall(require, ...)` → `config ok`, exit 0.
- Quickshell shell: dump 412 riadkov, `qmllint` exit 0.
- GPUI: `--self-test` OK, živé CPU/RAM/sieť, batéria None.
- Testy: cargo 304/304, npm 38/38.
- Binárka `/tmp/scarlix-studio` je debug build, 308 MB,
  nestripnutá (funkčná; release build patrí do bodu 1).

## Čo čaká na Morenu

Všetkých 9 krokov vyššie v živej session, najmä: hot-reload
palety, zapnutie pluginu, režimy enter/leave, výstup
`niri msg outputs`, živé widgety v qs shelli, GPUI bar na
Vega 11, Hyprland session, COSMIC import/aktivácia, keyring
roundtrip a health check proti reálnemu modelu.
