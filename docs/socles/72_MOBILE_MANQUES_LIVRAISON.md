# Mobile : manques relevés au recompte du 27 décembre (livraison)

Source : `RECOMPTE_808_LOTS_2026-12-27.md`, section « Manques mobiles connus ». Chaque manque a été vérifié dans le code avant d'être codé.
Android (Kotlin, Compose) et iPhone (Swift) ; aucun droit nouveau, le serveur juge tout. Rien n'est gardé hors ligne.

## Livré

| Manque | Verdict | Livré |
|---|---|---|
| Livret du lycée (LSL, socle 23, B11) | réel | Module `LSL_LIVRET` (rang 99). Élève et famille : livret visé, engagements, demande d'explications (`/lsl/moi`, `/lsl/eleves/{id}/explications`). Professeur (droit `lsl.saisir`) : cours à renseigner et appréciation en brouillon ou validée (`/lsl/mes-cours`, `/lsl/appreciations`), version contrôlée par le serveur. Reste sur le web : tableur, visa, engagements, réponse du chef d'établissement. |
| Observations de défense (D11) | réel | Dans « Vie scolaire de l'enfant » et « Ma discipline » : « Présenter mes observations » quand le serveur le permet (`peut_deposer`) : geste écrit ou demande de rendez-vous, délai affiché, confirmation, clé d'intention. Route existante `POST /discipline/procedures/{id}/observations`. |
| Discipline côté élève (D11) | réel | **Réglage par établissement `discipline.eleve_voit_punitions`, éteint par défaut** (réglages de structure, socle 13). Coché, l'élève lit ses propres punitions et retenues (motif écrit pour la famille, état, lieu et date d'une retenue), jamais le motif interne, le donneur, les faits, les autres élèves ni la contestation (réservée au représentant légal) ; contrôle côté serveur (compte élève relié à la fiche demandée, réglage coché). Éteint : refus comme avant, la section n'apparaît pas sur mobile. Les faits restent réservés aux représentants légaux. |
| « Mon activité » et « L'établissement en chiffres » (L29) | réel | Modules `PILOTAGE_ACTIVITE` (rang 216, droit `pilotage.mon_activite`) et `PILOTAGE_CHIFFRES` (rang 101, personnel avec `pilotage.lire`) en lecture seule. **Dépendance** : routes `/pilotage/mon-activite` et `/pilotage/publications` seulement sur `claude/l29-pilotage-suite`, pas encore dans ENT. |
| Classement des scans (L5, D11) | réel, plus étroit que prévu | Module `CLASSEMENT_SCANS` (rang 218, droit `documents.deposer`) : choix de fichiers (PDF, JPEG, PNG), élève proposé d'après le nom du fichier, tiroir, confirmation, état ligne par ligne, via la route déjà versée `POST /eleves/{id}/documents`. Aucune file « à classer » n'existe côté serveur : la file est la sélection sur l'appareil. Aucune dépendance sur la branche des scans. |
| Écran ATSEM (L35) | réel | Module `ATSEM` (rang 103) « Ma classe » : classes du jour et élèves (prénom, nom), lecture seule (`GET /ecoles/atsem/classes`). **Accès jugé par le serveur** : `GET /ecoles/atsem/classes` refuse (403) toute personne qui n'est pas affectée comme ATSEM aujourd'hui (plus de liste vide) ; l'appli affiche alors « aucune classe aujourd'hui ». Le menu reste proposé au personnel sans l'écran École (le serveur n'a pas de droit propre à l'ATSEM). |

## Compilation des écrans iPhone

Les trois correctifs de la branche `claude/project-thread-72q36d` (liste d'élèves optionnelle du détail de classe, libellé `jour:` de `classeEcole`, titre du bulletin) sont repris ; ils sont identiques à ceux du paquet 16. Aucune autre erreur de compilation n'est visible dans le journal de la CI d'ENT (la dernière ne montrait que celle du bulletin).

## Vérifications

Tests Kotlin du cœur : 931 verts. Tests Swift du cœur : 905 verts (image Swift 6.1 de la CI). `ent-types` : test de contrat `discipline_d3` vert.
Écrans iPhone : syntaxe vérifiée seulement. **Non vérifié** : compilation des écrans Android (faite par la CI) et iPhone (SwiftUI, macOS requis),
fixtures de L29 contre le vrai serveur (comparées aux structures et aux formats de la branche, dates comprises).

## Contre-revue du 27 décembre

- Observations de défense (Android) : changer de geste coupait le texte à 300 caractères sans le dire ; il reste entier et le compteur signale le dépassement.
- Classer des scans (Android) : un fichier devenu illisible fermait l'application ; la ligne le dit et les autres partent. Lecture bornée au plafond.
- Classer des scans : les pièces déjà rangées ne comptent plus dans les 20 en attente (l'écran se bloquait).
- Coupure réseau : même message sur les deux applis (vérifier avant de recommencer). Longueurs comptées comme le serveur.
- Web : l'élève voit aussi ses punitions et retenues dans « Procédure disciplinaire » quand le réglage est coché (la section s'efface sinon) ;
  « Ma classe (ATSEM) » affiche « Aucune classe » quand le serveur refuse une personne non affectée, et non une erreur de chargement.

## Questions et décisions

- Élève : seuls punitions et retenues, derrière le réglage ; les faits restent aux représentants légaux.
- Un parent seulement « informé » ne peut pas déposer d'observations (réservé à l'élève et au représentant légal) ; l'élève majeur sans choix d'informer ses parents voit « Aucune procédure ».
- Visibilité du livret du lycée : élève et famille voient le module sans critère de niveau (un parent de collège voit « Aucun livret à afficher ») ; il faudrait un indicateur serveur pour le cacher.
- ATSEM : un droit ou une fonction dans `/auth/me` permettrait de ne montrer l'écran qu'aux ATSEM (le serveur refuse déjà les autres).
- Ordre d'entrée : cette branche doit entrer avec ou après `claude/l29-pilotage-suite`.
