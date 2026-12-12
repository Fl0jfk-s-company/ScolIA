# Socle 49 — lots RH16 et RH16b : mes bulletins (livraison)

## Livré
- **RH16** : `GET /rh/moi/bulletins` (liste), `GET /rh/moi/bulletins/{id}` (détail, journalisé en ajout seul dans `ent_paie_bulletin_lecture`, migration 3060). Seuls les bulletins d'un calcul `valide` du salarié de la session sortent. Android (`PaieBulletins.kt`, `MesBulletins.kt`) et iOS (`PaieBulletins.swift`, `MesBulletins.swift`).
- **RH16b** : `GET /rh/moi/bulletins/{id}/pdf` — bulletin en PDF produit à la demande (moteur `ent-pdf`, déterministe), même droit et même journal que le détail, `no-store`, pièce jointe.

- **Moteur d'émission dans l'API** (`ent-api/src/moteur_documents.rs`) : rendu `RenduPdfDocuments` (attestations et bulletins) et cachet derrière l'interface `CachetEtablissement`. En environnement non productif (`ENT_ENV` ∈ lab, labo, dev, local, test) : `CachetDeveloppement`, qui **ne scelle rien** (référence `dev-non-scelle`). Ailleurs : fail-closed, `CachetIndisponible`, l'émission est refusée tant que le vrai cachet (clé d'établissement, hébergement) n'est pas branché : il se substitue dans ce seul fichier.
- **Dépôt au coffre** : nature `paie.bulletin` (socle 7 : domaine RH, C3, sans vérification publique, conservation `paie_bulletin`), `POST /paie/calculs/{id}/deposer-bulletins` (droit `paie.valider` + `documents.emettre`, calcul validé exigé). Un document par bulletin, exemplaire d'agent dans « Mes documents » ; rejouable (fait d'origine `paie/bulletin/{id}`), réponse `{deposes, deja_deposes}`.

## Non livré, et pourquoi
- Le vrai cachet de production (scellement par clé d'établissement) : à brancher avec l'hébergement.
- Pas de route générique « émettre un document » pour les autres natures (attestations) : le moteur est prêt, les routes viendront avec les écrans du socle 7.
- Le dépôt automatique existe côté base (`paie_valider_et_deposer_a` : valide, puis dépose ; la validation reste acquise si le dépôt échoue, rejeu par la route de dépôt) mais **aucune route HTTP ne valide encore un calcul** (RH12b n'expose que la couche base) : la route de validation devra appeler ce service.
- Le PDF est un bulletin simplifié : les mentions légales de l'employeur (SIRET, convention, congés, cumuls) ne sont pas encore portées par le calcul.
- Mobile : iOS ouvre le PDF depuis le détail du bulletin (`paieMonBulletinPdf`, feuille de partage, fichier temporaire protégé). Android : chemin et liste blanche prêts (`CheminsPaieBulletins.pdf`), l'écran attend le téléchargement binaire d'`ApiClient` de la PR 509 (non versée).
