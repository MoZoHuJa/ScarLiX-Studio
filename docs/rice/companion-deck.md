# Companion deck a pokročilé efekty (Milestone Z)

Telefón/tablet ako dotykový deck z toho istého rice modelu,
audio-reaktívne widgety, elastic drag a Lottie motion widgety.
Návrh a export; nič sa neaplikuje automaticky.

## Úprimná hranica

Studio **nespúšťa LAN server a neotvára žiadny poslucháč**.
Deck sa navrhne v editore a exportuje ako čisté dáta
(`companion/deck.json`, `companion/effects.json`). Párovanie,
transport a revokácia patria companion runtime — existujúcej
ceste Z1 (Dekko/PhoneBox export) alebo budúcemu, zvlášť
schválenému Z2 runtime. Živé správanie s reálnym telefónom
je HW brána, nie tvrdenie tohto exportu.

## Deck stránky podľa kontextu

Stránky: normal / idle / gaming / agent / meeting / lock,
jedna stránka na kontext. Priorita je pevná a bezpečná:
lock > meeting > agent > gaming > idle > normal. Zamknutá
stránka je len na zobrazenie — validácia odmietne akciu na
lock stránke, takže citlivá stránka sa nikdy neukáže na
zamknutom PC. Dlaždice nesú len registrované ID akcií a
typovaný stav (toggle/slider/value/text) z widget-SDK push
hodnôt; príkazy a tokeny nikdy neopustia PC, zdieľaný rice
je redigovaný konštrukciou.

## Audio-reaktívne widgety

Vizuály bars/ring/glow/wave, zdroj výstup alebo mikrofón.
Číta sa len úroveň, nikdy audio dáta. Audio vyžaduje
explicitný opt-in, mikrofón vlastný samostatný opt-in.
FPS cap ≤ 60 a povinný sleep-after-idle rozpočet: v pokoji,
pri zamknutí a v gaming režime presne 0 fps, reduced motion
= statický rám. Bary sú deterministický centrovaný profil,
editor, export a testy sa zhodnú bez audio hardvéru.

## Elastic drag

Povrchy sa pri ťahaní natiahnu s odporom a po pustení sa
pružinou vrátia. Stretch je ohraničený (`maxStretchPx` ≤ 120),
stiffness/damping sú validované a spring krok je čistá
funkcia, ktorá príde do pokoja (potom 0 framov). Reduced
motion natiahnutie úplne odstráni, ťahanie zostáva 1:1.

## Lottie motion widgety

Asset sa odkazuje len prostým menom súboru (`.json`, bez
cesty a URL) a deklarovaná veľkosť je capnutá na 2 MiB.
Studio asset nikdy nevkladá, nesťahuje ani nespúšťa —
dodáva ho používateľ s vlastnou licenciou. Loop prehrávanie
musí mať rest rozpočet, reduced motion = statický prvý rám.
Náhľad v editore je placeholder, nie reálny asset.

## Neoverené

Živý deck na reálnom telefóne/tablete (párovanie, tap/hold,
stav dlaždíc, lock stránka), audio úroveň z reálneho
PipeWire, elastic drag v živej session a Lottie renderovanie
v shelli. Export to netvrdí; je to HW overenie ako bod 3.
