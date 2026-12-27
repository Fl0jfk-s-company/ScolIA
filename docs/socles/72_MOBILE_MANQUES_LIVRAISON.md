# Mobile : manques relevés au recompte du 27 décembre (livraison)

Source : `RECOMPTE_808_LOTS_2026-12-27.md`, section « Manques mobiles connus ». Chaque manque a été vérifié dans le code avant d'être codé.
Android (Kotlin, Compose) et iPhone (Swift) ; aucun droit nouveau, le serveur juge tout. Rien n'est gardé hors ligne.

## Livré

| Manque | Verdict | Livré |
|---|---|---|
| Livret du lycée (LSL, socle 23, B11) | réel | Module `LSL_LIVRET` (rang 99). Élève et famille : livret visé, engagements, demande d'explications (`/lsl/moi`, `/lsl/eleves/{id}/explications`). Professeur (droit `lsl.saisir`) : cours à renseigner et appréciation en brouillon ou validée (`/lsl/mes-cours`, `/lsl/appreciations`), version contrôlée par le serveur. Reste sur le web : tableur, visa, engagements, réponse du chef d'établissement. |
| Observations de défense (D11) | réel | Dans « Vie scolaire de l'enfant » et « Ma discipline » : « Présenter mes observations » quand le serveur le permet (`peut_deposer`) : geste écrit ou demande de rendez-vous, délai affiché, confirmation, clé d'intention. Route existante `POST /discipline/procedures/{id}/observations`. |
| Discipline côté élève (D11) | réel, **décision à prendre** | Le serveur réserve punitions, retenues et faits au représentant légal ; l'élève ne voit que les procédures dont il est destinataire (déjà dans « Ma discipline »). Rien n'est contourné. Ouvrir plus demande une décision (motif interne, donneur, contestation). |
| « Mon activité » et « L'établissement en chiffres » (L29) | réel | Modules `PILOTAGE_ACTIVITE` (rang 216, droit `pilotage.mon_activite`) et `PILOTAGE_CHIFFRES` (rang 101, personnel avec `pilotage.lire`) en lecture seule. **Dépendance** : routes `/pilotage/mon-activite` et `/pilotage/publications` seulement sur `claude/l29-pilotage-suite`, pas encore dans ENT. |
| Classement des scans (L5, D11) | réel, plus étroit que prévu | Module `CLASSEMENT_SCANS` (rang 218, droit `documents.deposer`) : choix de fichiers (PDF, JPEG, PNG), élève proposé d'après le nom du fichier, tiroir, confirmation, état ligne par ligne, via la route déjà versée `POST /eleves/{id}/documents`. Aucune file « à classer » n'existe côté serveur : la file est la sélection sur l'appareil. Aucune dépendance sur la branche des scans. |
| Écran ATSEM (L35) | réel | Module `ATSEM` (rang 103) « Ma classe » : classes du jour et élèves (prénom, nom), lecture seule (`GET /ecoles/atsem/classes`). **Limite** : le serveur n'a pas de droit propre à l'ATSEM (la fonction vient de l'équipe de classe) ; le module est proposé au personnel qui n'a pas l'écran École, une personne non affectée voit « aucune classe aujourd'hui ». |

## Compilation des écrans iPhone

Les trois correctifs de la branche `claude/project-thread-72q36d` (liste d'élèves optionnelle du détail de classe, libellé `jour:` de `classeEcole`, titre du bulletin) sont repris ; ils sont identiques à ceux du paquet 16. Aucune autre erreur de compilation n'est visible dans le journal de la CI d'ENT (la dernière ne montrait que celle du bulletin).

## Vérifications

Tests Kotlin du cœur : 927 verts (dont les tests de visibilité des modules, mis à jour pour « Ma classe » chez le personnel sans droit). `ent-types` : test de contrat `discipline_d3` vert. **Non vérifié ici** : compilation Swift et Compose, tests Swift, fixtures contre le vrai serveur (celles de L29 sont écrites d'après les structures de la branche).

## Questions et décisions

- Élève : punitions, retenues et faits (voir plus haut).
- Un parent seulement « informé » ne peut pas déposer d'observations (réservé à l'élève et au représentant légal) ; l'élève majeur sans choix d'informer ses parents voit « Aucune procédure ».
- Visibilité du livret du lycée : élève et famille voient le module sans critère de niveau (un parent de collège voit « Aucun livret à afficher ») ; il faudrait un indicateur serveur pour le cacher.
- ATSEM : un droit ou une fonction dans `/auth/me` permettrait de ne montrer l'écran qu'aux ATSEM.
