# `ent-ocr` : lecteur de scans (socle 48, CG21)

Programme à part, lancé par le serveur comme un processus isolé pour lire les factures scannées ou photographiées. Aucun réseau,
aucune base, aucun secret. Sans lui, rien ne change : le scan se saisit à la main.

## Installation sur un serveur

1. `cargo build --release` dans ce dossier.
2. `python3 -I scripts/modeles.py /opt/ent-ocr/modeles` (à la construction de l'image, jamais à l'exécution).
3. Fournir ONNX Runtime (bibliothèque partagée, licence MIT) et poser sur le serveur :
   `ENT_OCR_COMMANDE=/opt/ent-ocr/ent-ocr`, `ENT_OCR_MODELES=/opt/ent-ocr/modeles`, `ORT_DYLIB_PATH=…/libonnxruntime.so`.

Pas encore branché au déploiement ni à la CI : les images Docker ne le construisent pas, et la CI d'ENT ne compile pas ce dossier.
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
