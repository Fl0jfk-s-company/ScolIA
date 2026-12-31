# Compléments des socles 10 (emploi du temps) et 15 (absences du personnel)

Manques relevés par la vérification du 29 décembre 2026, vérifiés dans le code puis comblés.

## Fait

| Fiche | Manque | Ce qui existe maintenant |
|---|---|---|
| 10/T3 | Aucun écran pour modifier une séance | Web `/web/edt/seances` : déplacer, changer de salle ou d'horaire, ajouter, fusionner, remplacer, annuler, lever une modification, corriger le passé. La vue de la semaine montre les heures changées et les séances ajoutées (défaut corrigé). |
| 10/T12 | Un professeur ne pouvait déposer aucune demande | Dépôt depuis un de ses cours : web, Android, iOS. |
| 10/T13 | Personne n'était averti d'une demande | Avis au collègue, à l'adjoint et au demandeur. |
| 10/T8b, T1 | Ni verrou, ni échange, ni annuler | Atelier : verrouiller un cours ou tout, ne laisser libre qu'une classe avant recalcul (EDT-128), échanger deux cours, annuler et rétablir les retouches. |
| 15/A4, A12 | Le remplaçant n'était jamais averti | Avis de sollicitation, désignation, réponse, expiration et annulation ; écran « Mes remplacements de cours » sur Android et iOS. |
| 15/A7 | Pas d'export au rectorat | File « Rectorat » : liste, export CSV (nature codée seulement), marquage, bordereau du jour. |
| 15/A1 | L'agent n'apprenait pas la décision | Avis à la prise en compte, au refus, à la demande de précision et à l'annulation, sans nature ni motif. |
| 10/T4 | Pas d'écran « où est tel élève » ni « élèves sans cours » (EDT-109, 111, 219) ; présence d'un personnel absente du web (110) | `/web/edt/localiser` et module mobile « Où est… ? » : recherche journalisée avec son usage, liste nominative de permanence par heure, « disponible / non disponible » journalisé. |
| 10/T4 | Écran du hall (217) | Liens révocables, page publique `/web/affichage-hall` : changements du jour sans nom de personnel, motif ni élève. |
| 10/T4 | Relevé des localisations (218) | Direction et CPE : mêmes élèves cherchés trois fois ou plus, ou réponses refusées, sur 92 jours au plus. |
| 10/T4 | État du remplacement pour les familles (228) | Semaine de l'élève et de la classe : « Remplacement en recherche » ou « Remplacé par… », jamais le motif. |
| 10/T4 | Accusé d'un changement de moins de 24 h (238) | « J'ai vu » (web, mobile) ; sans accusé une heure avant, le CPE est alerté une fois. |
| 10/T2 | Aucune réaction aux fermetures, jours fériés, grilles ou services changés après publication | Les séances à venir sont recalculées dans la minute (tâche `edt.regeneration`) ; ce qui a commencé ne bouge pas. Un poste vacant s'affiche « Cours non assuré (poste à pourvoir) » dans la semaine de l'élève et de la classe. |
| 10 (signalé au versement) | Créneaux importés sans cours ni service : le professeur ouvrait un appel vide | Le créneau qui lui est attribué (ou qu'il remplace ce jour-là) fait foi : l'appel porte les élèves de la classe. Les créneaux rattachés à un cours ou un service gardent la règle par public. |
| 15/A5 | Suppléance sans aucun écran (ABP-180, 181, 239) | Onglet « Suppléance » de la fiche d'absence (web, droit de suppléance) : demande à l'employeur, réponse, nomination sur chaque service, état du remplacement. Pas d'écran mobile : tâche de secrétariat et de direction. |
| 15/A3 | Présence d'un agent sans écran (155), calendrier des absences absent (173) | Page `/web/personnel/presences` : semaine des absences (noms seuls, « à confirmer ») et réponse présent, absent ou inconnu. Reste : impact AESH, postes et engagements d'autres socles (152 à 154), non calculé. |
| 15/A2 | Gels, purge à la demande et confidentialité sans écran (161 à 164), export de ses données (149) absent | Onglet « Conservation » de la fiche, page « Conservation des absences » (effacements à venir), bouton « Télécharger mes absences (CSV) ». L'extrait complet des données reste la demande RGPD. |

## Limites

- Annuler et rétablir ne valent que tant que la page de l'atelier reste ouverte ; le retrait et l'ajout d'un cours ne sont pas annulables.
- Rectorat : pas de compteurs annuels à plafond par nature (ABP-291).
- iOS : pas de chaîne Swift dans l'environnement de travail ; la CI compile le cœur et les captures.
- Écran du hall : l'adresse n'est montrée qu'à la création (seule l'empreinte est gardée).
- Restent ouverts : cours vacant jamais encore projeté (placé sans intervenant : aucune séance datée, seulement compté au contrôle de publication), impact AESH, postes et engagements (15/A3).
- Non joué en local : l'essai serveur des pages (`ent-web-server`, `tests/absences_personnels.rs`, page `/web/personnel/presences` ajoutée à la liste), faute de disque. À jouer par la CI.
