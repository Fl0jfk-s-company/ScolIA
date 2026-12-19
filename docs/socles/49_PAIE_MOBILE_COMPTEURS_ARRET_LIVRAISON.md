# Socle 49 — paie sur mobile : mes compteurs et l'arrêté de la période (fiche RH-M1, tranches « compteurs » et « arrêté »)

Deux modules du registre (Android Kotlin/Compose et iOS SwiftUI), **sans route serveur neuve** : ils consomment
`ent-api/src/paie_rh.rs` (RH2a, RH3a) et `ent-api/src/paie_rh_temps.rs` (RH4c). Les bulletins, « Mon espace RH » et « Mes
variables de paie » existaient déjà (sections de « Mon compte »).

| Module | Ordre | Visible pour | Contenu |
|---|---|---|---|
| `MES_COMPTEURS` « Congés et contrat » | 193 | tout le personnel | soldes de congés et de repos (jours ou heures), contrats (type, période, quotité effective, état). Lecture seule. Poser un congé : « Mes absences » (déjà là). |
| `ARRET_PAIE` « Arrêté de la paie » | 194 | personnel avec `paie.arreter` | périodes (ouvertes d'abord), résumé des anomalies, motif d'une anomalie bloquante, arrêt de la période après confirmation. |

- Routes : `GET /rh/compteurs/moi`, `GET /rh/mes-contrats` ; `GET /paie/periodes`, `GET /paie/periodes/{id}/controles`,
  `POST …/anomalies-motivees` (motif 3 à 300 caractères, tracé), `POST …/arret` (rejouable sans effet). Contrat :
  `contrat/mobile/routes.d/{paie_compteurs,arret_paie}.txt`, fixtures `contrat/mobile/{paie_compteurs,arret_paie}/`, tests
  `ContratModule` sur les deux plateformes.
- Le serveur décide de tout : droit, refus s'il reste une anomalie bloquante non motivée, refus de toucher à sa propre paie
  (R-RH22), variables figées une fois la période arrêtée. Le bouton « Arrêter » n'est actif que sans anomalie bloquante non
  motivée, mais le serveur reste juge. **Aucune rémunération n'est lue ni affichée** ; rien n'est gardé hors ligne.
- Une clé d'idempotence par intention (motif, arrêt) : un envoi rejoué ne double rien.
- Les listes de modules des tests de caractérisation (`CoreTest`, `CoreTests`) gagnent `MES_COMPTEURS` pour le personnel.

**Hors périmètre, à rouvrir :** la fiche demande une **biométrie** pour l'arrêt. Le serveur n'exige pas de ré-authentification
passkey sur `POST /paie/periodes/{id}/arret` (la fiche RH4c la prévoit, le code ne l'a pas) : la demander seulement côté appli
n'aurait aucune valeur de sécurité. À ajouter avec la signature des écritures (MB4c) quand le serveur l'exigera. La
réouverture, le calcul, la DSN et la saisie des variables restent sur le web (D-003).

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écrans Compose et tout le Swift (CI Android et Mac).
