# Socle 44 — Ressources matérielles, prêts et maintenance

**Date :** 2026-12-05 — **Statut :** conception rédigée par le fil 14 (Sonnet) sur demande du coordinateur, **à valider par Florian** ; le lot M1 est codé en local sur cette base. Aucun accès à la base ni aux secrets de production.
**À lire avec :** `CLAUDE.md`, `docs/SOCLES.md` (§ 44, 5, 10, 45), `docs/DECISIONS.md`, `docs/ROLES_ET_DROITS.md`, `docs/socles/05_STRUCTURE.md` (salles), `docs/socles/42_SORTIES_VOYAGES.md` (modèle de conception suivi), `docs/socles/41_INTERNAT.md` (clés, chambres).

**Conventions.** **[F]** fait vérifié dans le dépôt ; **[R]** recommandation ; **[H]** hypothèse à valider ; **[Q]** question ouverte pour Florian.

Sommaire : §1 Thèse · §2 Existant · §3 Acteurs et ce qu'ils vivent · §4 Situations réelles et cas limites · §5 Frontières · §6 Concepts · §7 Règles · §8 Modèle de données · §9 Droits · §10 Lots · §11 Questions ouvertes

---

## 1. Thèse

Un établissement possède des **choses** : ordinateurs, tablettes, vidéoprojecteurs, manuels, clés, instruments, matériel de sport et de laboratoire. Ces choses sont prêtées, réparées, perdues, retrouvées, amorties. Aujourd'hui elles vivent dans un tableur, un cahier de prêt et la mémoire de la personne en charge. Le socle 44 donne à chaque chose **une identité, un état, un responsable à chaque instant et un historique**, sans jamais en faire un outil de surveillance des personnes.

Principes [R] :

1. **Une chose a toujours un détenteur connu** : l'établissement (en rayon), une personne (prêt), un lieu (affectation fixe) ou personne (perdu, sorti de l'inventaire). Il n'y a pas d'état « on ne sait pas » silencieux : un objet non rendu à la date prévue devient visible, pas invisible.
2. **Le prêt est un fait daté et signé**, pas une case à cocher : qui, quoi, depuis quand, jusqu'à quand, état au départ, état au retour, caution éventuelle. L'historique est en ajout seul.
3. **Le parc est compté en exemplaires ou en objets suivis.** Un manuel est un *type* avec des exemplaires ; un ordinateur est un objet suivi (numéro de série, étiquette). Les petites fournitures ne sont pas suivies (hors périmètre).
4. **La panne est une demande, pas un coup de fil.** Tout agent signale une panne ou un besoin en deux gestes ; le gestionnaire voit une file ordonnée par urgence et ancienneté ; le demandeur voit l'avancement.
5. **Données d'élèves minimales.** Le prêt à un élève ne stocke que l'élève et l'objet ; aucun motif, aucune situation familiale. Une caution n'est pas un paiement : l'encaissement relève du socle 25.
6. **Rien n'est envoyé sans geste humain** : les rappels de retard sont des propositions que le gestionnaire valide (R-M7).

## 2. Existant

- **[F]** Les salles (`ent_salle`, migration 076) et leur réservation sans conflit avec l'emploi du temps existent ; les écrans web « salles » aussi (`modules::agenda::salles`). Le socle 44 **ne les refait pas**.
- **[F]** Aucune table de biens, de prêts ni d'interventions dans le dépôt.
- **[F]** Le socle 41 (internat) gère les chambres ; le socle 42 gère le matériel de sortie sous forme de trousses sanitaires seulement.
- **[H]** Les établissements utilisent aujourd'hui un tableur ; l'import de l'inventaire existant est donc un lot de reprise (lot M4).

## 3. Acteurs et ce qu'ils vivent

| Acteur | Ce qui lui fait perdre du temps | Ce qui le ravirait |
|---|---|---|
| **Gestionnaire / intendance** | Retrouver qui a l'ordinateur n° 14 ; inventaire de fin d'année à la main ; relances de retard | Scanner une étiquette et voir la fiche ; liste « à rendre avant les vacances » prête ; inventaire par pointage |
| **Secrétariat / accueil** | Prêter une clé ou un chargeur sans trace | Prêt en trois champs, retour en un geste |
| **Professeur** | Signaler un vidéoprojecteur en panne sans savoir si c'est pris en compte ; réserver un chariot de tablettes | Demande en deux gestes, avancement visible, réservation d'un lot |
| **Agent technique / maintenance** | Tâches reçues par oral | File ordonnée, bon d'intervention, clôture avec temps passé |
| **Direction** | Ne pas voir le parc obsolète, les non-rendus, le coût des pannes | Tableau de bord (nombre, âge, pannes, non-rendus) sans nom d'élève |
| **Élève / famille** | Ne pas savoir quand rendre le manuel ou la tablette | « Mon matériel » : ce que j'ai, à rendre pour quand |

## 4. Situations réelles et cas limites

1. Un manuel est rendu abîmé : état au retour comparé à l'état au départ ; la différence est une **constatation** (jamais une facturation automatique, R-M8).
2. Un élève quitte l'établissement avec du matériel : la sortie de l'élève (socle 3) crée une **tâche** « matériel à récupérer » ; rien n'est bloqué automatiquement.
3. Un objet prêté est déclaré perdu : état `perdu`, fin du prêt, trace ; une caution éventuelle est signalée au socle 25, qui décide.
4. Une tablette est prêtée à une classe pour la semaine : prêt à un **groupe** (classe) avec un responsable nommé ; le détail par élève est facultatif.
5. Deux prêts se chevauchent pour le même objet : refusé par la base (une seule période de prêt ouverte par objet).
6. Un objet en réparation ne peut pas être prêté ; un objet prêté ne peut pas être mis en réparation sans retour préalable ou déclaration de panne chez l'emprunteur.
7. Un agent signale deux fois la même panne : la file regroupe par objet quand l'objet est connu (demande liée à une demande ouverte, pas de doublon silencieux).
8. L'objet n'est pas dans l'inventaire (une fuite d'eau) : la demande peut viser un **lieu** (salle) au lieu d'un objet.
9. Fin d'année : l'inventaire pointé fait apparaître des objets « non retrouvés » : un geste explicite les marque `perdu` ; aucune disparition silencieuse.
10. Un mineur emprunte : le prêt est lié à l'élève, les responsables légaux voient « Mon matériel » de leur enfant, rien d'autre.

## 5. Frontières

| Avec | Règle |
|---|---|
| Socle 5 (structure) | Les salles restent là-bas ; une demande d'intervention peut viser une salle. |
| Socle 10 (emploi du temps) | La réservation d'un équipement mobile (chariot) réutilisera le moteur des salles (lot M3). |
| Socle 24-25-26 (finances) | Une caution est un fait signalé ; la facture ou le règlement est ailleurs. |
| Socle 41 (internat) | Chambres et clés d'internat restent au socle 41 ; les clés de locaux sont des biens du socle 44. |
| Socle 45 (CDI) | Les prêts de livres du CDI relèveront du socle 45, qui réutilisera le modèle de prêt de ce socle. |
| Socle 42 | Le matériel emporté en sortie est un prêt à un groupe ; lien possible, pas obligatoire. |
| Socle 3 (inscriptions) | Départ d'un élève : tâche de restitution (§4.2). |

## 6. Concepts

- **Bien** : objet suivi (étiquette, catégorie, libellé, numéro de série facultatif, date d'acquisition, état, lieu d'affectation). États : `en_service`, `en_reparation`, `perdu`, `reforme`.
- **Catégorie** : `informatique`, `audiovisuel`, `manuel`, `cle`, `sport`, `laboratoire`, `mobilier`, `autre`.
- **Prêt** : période (début, retour prévu, retour effectif) d'un bien à un **emprunteur** (élève ou agent). Un seul prêt ouvert par bien.
- **Demande d'intervention** : signalement (panne, besoin, sécurité) sur un bien ou un lieu, avec urgence, état (`ouverte`, `en_cours`, `resolue`, `refusee`) et historique de suivi.

## 7. Règles

- **R-M1** Un bien appartient à un seul établissement (RLS) ; aucune visibilité croisée.
- **R-M2** Un seul prêt ouvert par bien (contrainte en base).
- **R-M3** Un bien `en_reparation`, `perdu` ou `reforme` ne se prête pas.
- **R-M4** L'historique des prêts et des suivis est en ajout seul.
- **R-M5** Le retour prévu ne précède pas le début ; l'emprunteur est un élève **ou** un agent, jamais les deux ni aucun.
- **R-M6** Lire « Mon matériel » : l'élève, ses responsables légaux ayant autorité ; le personnel ne voit que ce que son droit de gestion autorise.
- **R-M7** Aucun message automatique : les prêts en retard sont **listés** ; le rappel est un geste du gestionnaire.
- **R-M8** Aucune facturation, retenue ou sanction n'est déclenchée par un état au retour.
- **R-M9** Toute demande d'intervention ordinaire est ouverte par tout le personnel ; le suivi et la clôture sont réservés aux gestionnaires.
- **R-M10** Un bien se réforme (sortie d'inventaire datée), il ne se supprime pas.

## 8. Modèle de données (lot M1)

- `ent_materiel_bien` : id, établissement, étiquette (unique par établissement), catégorie, libellé, numéro de série, acquis_le, état, lieu_libelle, version, créé_le.
- `ent_materiel_pret` : id, établissement, bien_id, emprunteur_eleve_id *ou* emprunteur_user_id, debut, retour_prevu, retour_le, etat_depart, etat_retour, créé_par ; unicité d'un prêt ouvert par bien.
- `ent_materiel_intervention` : id, établissement, bien_id *ou* lieu_libelle, demandeur_user_id, nature, urgence, description, état, créé_le ; `ent_materiel_intervention_suivi` (ajout seul).
- Tables d'élèves : `ent_materiel_pret` porte `eleve_id` → entrée dans le registre de fusion et le registre des données.

## 9. Droits

- **M1 réutilise le catalogue existant** (aucune nouvelle action : le catalogue est repéré par position dans les tests d'`ent-auth`, et plusieurs fils y ajoutent des droits en parallèle) : **gérer** = `agenda.lieux.gerer` (direction, administrateur, secrétariat) ; **signaler et suivre ses demandes** = `agenda.lieux.lire` (tout le personnel). C'est une hypothèse [H] : `materiel.gerer` et `materiel.demander` deviendront des actions propres quand le rôle de l'intendance sera tranché (Q-M1).
- Lecture de « Mon matériel » des élèves et familles : voir R-M6, par lien familial et compte élève (lot M2, pas d'action de catalogue).

---

## 10. Lots

| Lot | Contenu | État |
|---|---|---|
| **M1** | Inventaire, prêts et retours, retards (liste), demandes d'intervention et suivi : base, API, tests | codé (migration 4400) |
| M2, M2b | Écrans web Leptos : inventaire, prêts en cours, file d'interventions, signalement, formulaire de prêt avec choix de l'emprunteur | codé |
| **M3** | Réservation de matériel mobile (aucun chevauchement, y compris en concurrence) ; prêt à une classe avec responsable nommé | codé (migration 4401), écrans web : réserver, planning, marquer réservable ; choix de la classe dans le formulaire de prêt : à faire |
| **M4** | Import de l'inventaire existant (tableur CSV, tout ou rien, simulation), inventaire par pointage, étiquettes à imprimer | codé (migration 4402), écrans web |
| **M5** | Tableau de bord direction (parc, âge, pannes, retards), matériel à récupérer au départ d'un élève (listé, jamais bloquant) | codé (aucune migration), écrans web |
| **M6** | Mobile (Android et iOS) : scan d'étiquette, signalement de panne, suivi de ses demandes ; route serveur de recherche par étiquette | codé (aucune migration), voir `44_MATERIEL_M6_LIVRAISON.md` |

## 11. Questions ouvertes

- **[Q-M1]** Qui tient l'inventaire dans un établissement type : intendance, secrétariat ou un référent numérique ? (détermine le rôle porteur de `materiel.gerer`).
- **[Q-M2]** Les manuels (exemplaires nombreux) sont-ils suivis par exemplaire ou seulement par quantité ? M1 les suit par exemplaire étiqueté ; une gestion en quantité serait un lot ultérieur.
- **[Q-M3]** Une caution se matérialise-t-elle comme une facture du socle 24 ? Non décidé ; M1 ne stocke aucun montant.
- **[Q-RM32, pour le DPO] Durées de conservation à confirmer.** Valeurs proposées (conception §21.3), réglables par établissement (écran « Pilotage du matériel », droit `conservation.lots.valider`) : prêts et constats 12 mois ; prêts facturés 60 ; clés rendues 12 ; casiers 12 ; réservations 12 ; conventions de mise à disposition 60 ; demandes d'intervention 36 ; registre de sécurité 120. **La suppression est éteinte tant que l'établissement n'a rien enregistré.** Seules les cinq premières durées suppriment quelque chose ; les trois dernières sont enregistrées sans suppression automatique. Non couverts : biens (jamais supprimés, R-RM2), demandes de reprographie sans PDF (socle N1), PDF (réglage par site). Le journal des consultations n'a pas de durée.

## 12. Refus de la conception restant à construire

- **CRM-20, 21, 22** (sortie d'inventaire) : la référence de la délibération, l'attestation d'effacement et le propriétaire du bien ne sont pas enregistrés ; `reforme` passe sans contrôle. Demande un lot « sortie d'inventaire » (colonnes, saisie, écran).
- **CRM-41** : la confirmation au-delà du plafond CFC est demandée par l'écran web ; le serveur avertit sans bloquer (Q-RM26), les autres clients aussi.
- **CRM-43 / 58** : pas de case « contient des données d'élèves » (rappel à l'écran seulement) ni d'effacement 7 jours après « prête ».
- **CRM-26** : rappel à l'écran ; aucune détection de nom (un avertissement ciblé révélerait des élèves protégés) et aucune transmission externe n'existe encore.
- **CRM-02** : aucun endroit du socle n'enregistre une caution ; rien à refuser.
