# Socle 22 — lot C5 « attestations » : livraison

**Date :** 2026-12-05 — **Branche :** `claude/competences-c5` — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* (PostgreSQL 16 local, base neuve, `ENT_ENV=test`) ; **CI GitHub : voir la PR** ; **non validé par Florian ; non prêt pilote.**
Migration **2449**. Conception : `22_COMPETENCES.md` §11, §13.4 (CC-37 à CC-41), §17.5 (CMP-115, 180, 183 à 187), R-C15.

## 1. Ce qui est fait (serveur)

| Sujet | Contenu | Où |
|---|---|---|
| **Types** (CMP-115) | les six types nationaux (ASSN, ASSR 1, ASSR 2, AER, PSC, Pix) sont repris dans l'établissement à la première lecture (idempotent) ; l'établissement crée ses types (D-022, ex. SST) avec une durée de validité facultative, règle cette durée, archive (jamais de suppression) | `2449`, `GET/POST /competences/attestations/types`, `PUT …/types/{id}`, `POST …/types/{id}/archive` |
| **Saisie en liste** (CMP-180, 186) | une ligne par élève (`obtenue` avec date, `non_obtenue`, `dispense` sans date ni motif, CC-39) ; **tout ou rien** ; origine `saisie`, `import`, `ecole` (CC-38) ou `reprise` ; fin de validité calculée à partir de la durée du type (CC-41) ; l'élève qui a déjà l'attestation se corrige, il ne se ressaisit pas | `POST /competences/attestations` |
| **Correction, renouvellement, annulation** (CMP-183, CC-40) | motif obligatoire ; version lue contrôlée (modification concurrente refusée) ; chaque état gardé à l'historique en ajout seul ; une annulée est définitive, on saisit à nouveau | `PUT /competences/attestations/{id}`, `POST …/annulation`, `GET …/historique` |
| **Lecture** (CMP-187, 209, R-C15) | `GET /eleves/{id}/attestations` : la famille et l'élève ne voient **que** les attestations obtenues (« non obtenue » et « dispensé » ne sortent jamais), et rien si la lecture des bulletins leur est fermée (restriction) ; le personnel de saisie voit tout sauf les annulées, réservées à qui corrige | idem |
| **Alertes** (CMP-184, 185) | attestations à renouveler ou expirées (`dans_jours`, 60 par défaut) ; élèves d'une classe sans l'attestation (un dispensé n'est pas un manque) | `GET …/a-renouveler`, `GET …/manquantes?type_id&classe_id` |
| **Droits** | `competences.attestations_saisir` (secrétariat, direction, administrateur : établissement ; professeur : les élèves de ses classes) ; `competences.attestations_corriger` (secrétariat, direction, administrateur) ; types : `competences.referentiels_gerer` (direction, administrateur) | `actions.rs` (catalogue : 331 actions) |
| **Événements** | `competences.attestation_enregistree`, `competences.attestation_corrigee` ; enveloppe neutre (identifiant seulement, jamais un statut ni une date) | `competences_c5.rs` |

## 2. Tests

`tests_competences_c5.rs` (ent-db, feature `labo`, 5 scénarios) + 2 tests purs : types nationaux repris et idempotents, famille refusée, création réservée à la direction, doublon de code (y compris national), type archivé ; liste atomique (élève hors classe refuse toute la liste, rien n'est écrit), doublon refusé, dates invalides, origine `ecole` ; famille ne voit que les obtenues, parent sans droit sur les notes refusé, annulée masquée ; correction (droit, motif, version périmée, historique), gardes de la base (suppression, élève changé, historique modifié) ; renouvellement et liste des expirées ; manquantes.

## 3. Décisions prises sans question (D-069)

1. **Types de l'établissement = `competences.referentiels_gerer`** (direction, administrateur) : la conception cite aussi le secrétariat (CMP-115) ; un droit dédié viendra si la direction délègue.
2. **Un renouvellement est une correction** (`geste = renouvellement`, nouvelle date, la durée du type recalcule la fin de validité) : une seule attestation active par élève et type, l'ancien état reste à l'historique.
3. **« Dispensé » ne porte aucun motif** (CC-39, socle 34) ; la date est interdite sur un statut autre que `obtenue`.
4. **Manquantes** : pour un type et une classe donnés (la conception parle d'attestations attendues par niveau, trop imprécises dans le texte du référentiel national pour être codées).
5. **Fusion de deux fiches d'élèves** : `cmp_attestation` reste sur la fiche absorbée (`Reste`), la garde de la base interdisant de changer l'élève.

## 4. Reste pour le lot C5

Émission du document d'attestation par le socle 7 (CMP-182), duplicata pour ancien élève (CMP-189, CMP-263), import de fichier Pix ou ASSR avec rapprochement INE (CMP-181), alerte envoyée à l'élève et au professeur (CMP-188), pièce jointe, attestations attendues par niveau, mention de la certification Pix au livret, écrans Leptos. Les colonnes `document_id` et `piece_objet_id` sont posées sans clé étrangère en attendant le socle 7.
