# `ent-ocr` : lecteur de scans (socle 48, CG21)

Programme à part, lancé par le serveur comme un processus isolé pour lire les factures scannées ou photographiées. Aucun réseau,
aucune base, aucun secret. Sans lui, rien ne change : le scan se saisit à la main.

## Installation

Les deux images d'ENT le construisent et le posent dans `/opt/ent-ocr` avec les variables ci-dessous (`ent-rust/Dockerfile` et
`ent-rust/deploy/demo/Dockerfile.web`). La CI d'ENT le compile quand ce dossier change.

La bibliothèque ONNX Runtime posée est x86_64 seulement : une image construite pour ARM n'aurait pas de lecteur utilisable.

À la main sur un serveur Linux x86_64 :

1. `cargo build --release` dans ce dossier.
2. `python3 -I scripts/modeles.py /opt/ent-ocr/modeles` et `python3 -I scripts/onnxruntime.py /opt/ent-ocr` (ONNX Runtime,
   licence MIT). À la construction, jamais à l'exécution.
3. Poser `ENT_OCR_COMMANDE=/opt/ent-ocr/ent-ocr`, `ENT_OCR_MODELES=/opt/ent-ocr/modeles`,
   `ORT_DYLIB_PATH=/opt/ent-ocr/libonnxruntime.so`.

La limite de mémoire du processus n'est pas posée (seuls le temps, la sortie et la simultanéité sont bornés).

## Comparaison des lecteurs (2026-12-29)

24 factures inventées (`banc/factures_inventees.py`), 4 qualités d'image, 9 champs lus par les règles du serveur. Part des champs justes :

| Lecteur | Scan propre | Scan moyen | Photo de travers | Copie pâle |
|---|---|---|---|---|
| PP-OCRv6 small par `oar-ocr` (retenu) | 100 % | 100 % | 100 % | 98 % |
| Tesseract 5.3.4 `fra`, meilleur réglage testé | 98 % | 98 % | 62 % | 91 % |

`oar-ocr` : environ 0,8 s par page sur 4 cœurs, sans redressement préalable de l'image. Tesseract : environ 0,5 s ; un prétraitement
(redressement) l'améliorerait sans doute, non essayé. docTR n'a pas été essayé : ses poids ne sont pas téléchargeables d'ici.
Limite de la mesure : des images synthétiques, une seule mise en page de base ; refaire sur des factures réelles anonymisées.
