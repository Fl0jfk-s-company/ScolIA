# Socle 11 — mobile, groupe B : livraison (portage sur le registre de modules)

Cinq modules mobiles (Android Kotlin/Compose et iOS SwiftUI), portés depuis les PR brouillon 346, 336, 315 sur le
registre de modules (D1–D3) : un fichier par module, une ligne dans `RegistreModules` et `RegistreEcrans`, routes dans
`ent-rust/contrat/mobile/routes.d/<module>.txt`. Tout est en **lecture** côté serveur existant ; aucune route neuve.

| Module | Ordre | Public | Contenu | Routes |
|---|---|---|---|---|
| Agenda (`CALENDRIER`) | 85 | tous | agenda, travaux à faire (marquer fait), changements d'EDT | `routes.d/agenda.txt` |
| Relevé expliqué (`RELEVE`) | 187 | élève, famille | relevé par période, ce qui vient, rattrapages, glossaire | `routes.d/releve.txt` |
| Infirmerie (`INFIRMERIE`) | 188 | personnel `sante.registre.saisir` | file, arrivées, issues, registre PAI | `routes.d/sante.txt` |
| PAI (`MON_PAI`) | 189 | élève, famille | PAI de l'élève, en lecture | `routes.d/sante.txt` |
| Repas (`REPAS`) | 186 | élève, famille | menus, allergènes, droit au repas, dispenses | `routes.d/repas.txt` |
| Voyages (`VOYAGES`) | 183 | personnel `voyages.annuaire` | mes voyages à venir, détail encadrant | `routes.d/voyages.txt` |
| Ma part et journal (`MA_PART_VOYAGE`) | 184 | élève, famille | ma part et mes versements, journal des voyages | `routes.d/voyages.txt` |

## Écarts assumés avec les brouillons
- **336** : seule la partie « relevé V7 » est portée. La discipline famille existe déjà dans ENT (`DisciplineFamille`,
  lecture) ; le dépôt d'observation par la famille reste sur le web (D-003).
- **315** : `Cantine` (menus) existe déjà, les doublons de types ont été retirés ; la liste des sorties de la famille
  reste dans `Sorties` (`/voyages/famille`) et n'est pas dupliquée ; `Internat` existe déjà. Seuls « mes voyages » du
  personnel, la part d'argent et le journal sont ajoutés.
- Ordres < 210 pour garder NOTIFICATIONS puis PROFIL en dernier (tests de registre).

## Vérifié / non vérifié
- Testé en local : tests du noyau Kotlin (décodage, requêtes, règles d'écran, visibilité par profil).
- Non compilé ici : écrans Compose et tout le Swift (CI Android et Mac).
- Hors ligne : rien (agenda mis à part, comme avant) ; santé, argent et journal ne passent jamais par le cache.
- Photos du journal non rapatriées ; autorisations, paiements et pièces restent sur le web.
