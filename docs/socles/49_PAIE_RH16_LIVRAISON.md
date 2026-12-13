# Socle 49 — lots RH16 et RH16b : mes bulletins (livraison)

## Livré
- **RH16** : `GET /rh/moi/bulletins` (liste), `GET /rh/moi/bulletins/{id}` (détail, journalisé en ajout seul dans `ent_paie_bulletin_lecture`, migration 3060). Seuls les bulletins d'un calcul `valide` du salarié de la session sortent. Android (`PaieBulletins.kt`, `MesBulletins.kt`) et iOS (`PaieBulletins.swift`, `MesBulletins.swift`).
- **RH16b** : `GET /rh/moi/bulletins/{id}/pdf` — bulletin en PDF produit à la demande (moteur `ent-pdf`, déterministe), même droit et même journal que le détail, `no-store`, pièce jointe.

- **Moteur d'émission dans l'API** (`ent-api/src/moteur_documents.rs`) : rendu `RenduPdfDocuments` (attestations et bulletins) et cachet derrière l'interface `CachetEtablissement`. En environnement non productif (`ENT_ENV` ∈ lab, labo, dev, local, test) : `CachetDeveloppement`, qui **ne scelle rien** (référence `dev-non-scelle`). Ailleurs : fail-closed, `CachetIndisponible`, l'émission est refusée tant que le vrai cachet (clé d'établissement, hébergement) n'est pas branché : il se substitue dans ce seul fichier.
- **Dépôt au coffre** : nature `paie.bulletin` (socle 7 : domaine RH, C3, sans vérification publique, conservation `paie_bulletin`), `POST /paie/calculs/{id}/deposer-bulletins` (droit `paie.valider` + `documents.emettre`, calcul validé exigé). Un document par bulletin, exemplaire d'agent dans « Mes documents » ; rejouable (fait d'origine `paie/bulletin/{id}`), réponse `{deposes, deja_deposes}`.

- **Routes HTTP de RH12b** (`ent-api/src/paie_rh12.rs`) : `POST /paie/calculs` (lancer, `paie.calculer`), `GET /paie/calculs/{id}` (consulter, `paie.bulletins.lire`), `POST /paie/calculs/{id}/validation` (valider par un autre compte que le lanceur, `paie.valider` ; dépose les bulletins au coffre et rend `{calcul, depot, depot_erreur}`), `POST /paie/calculs/{id}/annulation`. Aucun contrôle de rôle dans la route : l'autorité est `ent-db`.

- **Liste des calculs** : `GET /paie/calculs` (employeurs et 36 derniers calculs, totaux seulement ; droit `paie.bulletins.lire` ou `paie.calculer`).
- **Écran web gestionnaire** `/web/paie/calculs` (entrée « Calculs de paie ») : lancer le calcul d'un employeur pour un mois, voir les bulletins calculés avec leurs anomalies, valider (confirmation, refusée au compte qui a lancé), annuler avec motif, redéposer les bulletins. Variables de paie : le lancement n'en envoie aucune (la saisie des variables n'a pas d'écran à ce jour).

## Non livré, et pourquoi
- Le vrai cachet de production (scellement par clé d'établissement) : à brancher avec l'hébergement.
- Pas de route générique « émettre un document » pour les autres natures (attestations) : le moteur est prêt, les routes viendront avec les écrans du socle 7.
- Le dépôt automatique existe côté base (`paie_valider_et_deposer_a` : valide, puis dépose ; la validation reste acquise si le dépôt échoue, rejeu par la route de dépôt) et la route HTTP de validation l'appelle.
- Le PDF est un bulletin simplifié : les mentions légales de l'employeur (SIRET, convention, congés, cumuls) ne sont pas encore portées par le calcul.
- Mobile : iOS ouvre le PDF depuis le détail du bulletin (`paieMonBulletinPdf`, feuille de partage, fichier temporaire protégé). Android : `paieMonBulletinPdf` rend les octets (testé en JVM) ; l'affichage du PDF attend une visionneuse commune avec le coffre (fournisseur de fichiers à déclarer dans le manifeste), non compilable ici.
