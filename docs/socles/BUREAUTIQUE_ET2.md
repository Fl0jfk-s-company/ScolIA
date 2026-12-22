# Socle 32 — rapport des lots ET2, ET2b et ET3a (code) : espaces de cours, accès des élèves, règles de dossier, groupes

**Date :** 2026-12-05 — **Branche :** `claude/project-thread-c9nqd6` (partie de `origin/ENT`).
**Conception :** `docs/socles/32_BUREAUTIQUE.md` (sur `origin/ent-mc0hoe`) §6.4, §8.1 à §8.3, §17.1, §18, §19.1, §24, §27.
**Niveau atteint :** *implémenté et testé* en local (voir §5). **Non validé** par Florian, **pas prêt pilote**, rien déployé, aucune donnée de production touchée.

## 1. Ce qui est livré

| ETR | Action | Où |
|---|---|---|
| 100 | Proposer à la rentrée un espace par cours (tâche, idempotente, un cours = un espace, cours sans professeur ignoré) | `espaces_proposer_cours` |
| 101 | Ouvrir l'espace aux élèves à une date choisie (défaut : rentrée, ou aujourd'hui) | `espaces_cours_ouvrir` |
| 102 | Reconduire la **structure de dossiers** d'une année antérieure (sans contributions) | `espaces_cours_reconduire` |
| 108, 109 | Archiver (lecture seule) ; rouvrir (animateur ou direction, un an après la fin d'année) | `espaces_cours_archiver`, `_rouvrir` |
| 140 | Membres effectifs ; l'origine (calculé, ajouté) n'est servie qu'aux animateurs | `espaces_cours_membres` |
| 141, 145 | Ajouter un membre nominatif (collègue actif ; élève seulement s'il est en cours chez l'animateur, R-ET12) | `espaces_cours_membre_ajouter` |
| 142 | Retirer un membre ajouté ou **exclure** un membre calculé (motif codé, daté) | `espaces_cours_membre_retirer` |
| 143 | Changer le rôle d'un membre ajouté ; un élève n'est jamais animateur | `espaces_cours_membre_role` |
| 144 | Ce que voit un élève arrivé en cours d'année (réglage) | `espaces_cours_visibilite_arrivant` |
| 146 | Transférer l'animation | `espaces_cours_transferer` |
| 147 | Historique des membres (journal) | `espaces_cours_historique_membres` |

**Migration 2644** (plage 2640–2659 du socle 32, imposée par la conception ; aucune collision avec 2900+ ni 2960+) : réglages sur `ent_espace`, un cours = un espace (index unique), clés composites vers `ent_cours` et `ent_annee_scolaire`, fonction `ent_espace_membres_a(établissement, espace, jour)` = **calculés − exclus + ajoutés** à la date (R-ET1, R-ET11). **Aucune table nouvelle** : compteurs RLS et registre des tables inchangés.

Membres calculés : professeurs = interventions actives du socle 6 (titulaire, co-enseignant, suppléant, intervenant : animateurs ; assistant : contributeur), repli sur le titulaire de compte d'un service sans intervention ; élèves = public du cours à la date (socle 5), à partir de la date d'ouverture, contributeurs (lecteurs si les contributions sont fermées). Un espace archivé garde les membres de l'année (calcul borné à la fin d'année). Les commandes ET1 lisent désormais cette fonction (espaces libres inchangés) ; l'ancienne vue ne contient plus que les ajoutés.

Cas limites couverts par test : CET-01 (élève qui quitte la classe), CET-02 (un seul espace), CET-04 (suppléance : transfert, titulaire garde l'animation), CET-05 (jamais sans animateur), archivage et réouverture, délai de réouverture.

## 2. Limites connues (honnêtes)

1. **Les élèves n'ont encore aucune porte d'entrée (ET2b).** Le droit `espaces.utiliser` n'est pas donné au rôle élève ; de plus, une **fiche « personne » d'élève n'existe que pour les majeurs** (`ent_personne.eleve_id`, migration 120) : les membres calculés élèves n'apparaissent que si cette fiche existe. ET2b doit créer la fiche à l'activation du compte, ouvrir le droit, appliquer R-ET22 (ZIP refusés), désarmer les PDF, journaliser les téléchargements, et le filtre « depuis son arrivée » (le réglage est stocké, pas encore appliqué à la liste).
2. **Reconduction des éléments** non faite : `ent_espace_version.objet_id` est unique ; partager un objet entre deux versions suppose de relâcher l'unicité et de compter les références avant l'effacement physique (purge de la corbeille). Seule la structure de dossiers est reconduite.
3. **Proposition** : branchée à l'ordonnanceur du serveur (tâche des espaces, au démarrage puis une fois par heure, `ENT_TACHES_ESPACES=0` la désactive) pour les cours de l'année en cours ; un cours créé en cours d'année reçoit son espace à la passe suivante. Pas de route ; l'avis aux professeurs est une notification neutre.
4. Gel d'élève, commentaires, signalements : lot ET6. Espaces `classe`, `groupe`, `projet`… : lot ET3. PP, CPE, AESH (rôles calculés autres que professeur et élève) : lots suivants (R-ET14 sur attestation du socle 35).
5. Aucun écran Leptos.
6. Pas de délai de grâce de 7 jours après la fin d'une intervention (alors que `ent_prof_sur_cours` en donne un en lecture) : à aligner si le pilote le souhaite.

## 3. Écarts et hypothèses (D-031)

- Un espace **proposé** se prépare déjà (les animateurs y déposent) ; seule l'**archive** est en lecture seule (`exiger_ouvert`).
- Réouverture : « dans l'année suivante » lu comme un an après la fin de l'année scolaire de l'espace.
- Plage de migrations : le pilote a demandé 2960–2979 ; non utilisée, la plage du socle 32 est propre et déjà au registre.

## 4. Routes

`POST /espaces/{id}/cours/ouvrir|archiver|rouvrir|transfert|arrivants|reconduire`, `GET|POST /espaces/{id}/cours/membres`, `GET …/membres/historique`, `DELETE …/membres/{personne}?motif=`, `POST …/membres/{personne}/role`. Droit et rôle d'espace relus en base dans chaque commande ; non-membre = 404.

## 5. Lot ET2b : l'élève dans l'espace de cours

- **Droit** : `espaces.utiliser` est accordé au rôle **élève** (modèle par défaut) ; ni création, ni partage, ni journal. Les familles n'ont rien (R-ET33). Le rôle d'espace reste relu en base dans chaque commande.
- **Fiche « personne » de l'élève** : créée à la première utilisation d'après son compte (`ent_eleve_compte`), une seule par élève (index unique) ; une fiche existante (élève majeur) est rattachée au compte.
- **Garde-fous** : annuaire des collègues et espace personnel refusés aux élèves et aux familles ; un cours d'une autre classe est « introuvable » ; **ZIP refusé** dans un espace avec élèves (R-ET22) ; téléchargements journalisés (déjà en ET1).
- Un élève ne modifie, ne renomme, ne supprime que ses propres éléments (garde d'auteur d'ET1, confirmée).
- **Reste** : filtre « depuis son arrivée » (réglage stocké, pas appliqué à la liste), désarmement des PDF des élèves (dépend du noyau du socle 7), espace personnel d'élève (quota 1 Gio), reconduction des éléments, R-ET16 appliqué aux écritures d'élèves quand le dernier animateur part (aujourd'hui garanti par les commandes de membres, pas par un contrôle à l'écriture).

## 6. Lot ET3a : règles de dossier et groupes

- **Règles de dossier** (`aucune`, `lecture_seule_eleves`, `depot_sans_lecture`, `animateurs_seuls`) : jusque-là la colonne existait mais **n'était appliquée nulle part**. Elles sont posées par un animateur (`espaces_dossier_regle`, route `POST /espaces/dossiers/{id}/regle`), la plus restrictive de la chaîne d'ancêtres s'applique (R-ET5 : restreint, n'élargit jamais), à l'accès aux éléments et dossiers, au parcours (sous-dossiers masqués, dépôts des autres masqués) et aux dépôts. Un animateur n'est jamais restreint ; un partage nominatif reste possible.
- **Groupes d'élèves** (ETR-103, ETR-104) : aperçu de répartition (alphabétique ou aléatoire à graine donnée, effectifs équilibrés, reproductible), création de groupes dans un espace de cours (élèves choisis parmi ceux du parent, un groupe par élève, animateurs = ceux du cours, calculés), archivage et réouverture qui suivent le parent. Routes `POST /espaces/{id}/groupes/apercu` et `POST /espaces/{id}/groupes`.
- **Pas fait** : espaces `service`, `instance`, `delegues` (leurs tables n'existent pas encore ; voir ET3b ci-dessous), alerte à la création d'un groupe quand deux élèves sont sous interdiction de contact (CET-11, dépend des socles 4 et 13), co-animateurs ajoutés du parent dans les groupes.
- **Appartenance datée** : un élève n'est membre d'un groupe que tant qu'il l'est de l'espace de cours parent à la date (public du cours et non exclu, ou ajouté au parent) ; dans un espace de classe, un professeur dont les interventions sont finies et un élève sorti de l'établissement ne sont plus membres.
- Note : la migration 2644 a été complétée (groupe : professeurs du cours du parent) tant qu'elle n'est pas versée dans ENT.

## 6 bis. Lot ET3b : espaces de classe, d'équipe et de projet

- **Classe** (`POST /espaces/ancres` `{type:"classe", id}`) : professeur principal animateur, autres professeurs de la classe contributeurs (services ou interventions à la date), élèves de la classe lecteurs (affectations à la date, calculés, jamais recopiés). Créé par un animateur calculé ou la direction ; refusé s'il n'aurait aucun animateur (R-ET16) ; un seul espace par classe (index unique).
- **Équipe** (`{type:"equipe", id}`) : coordinateurs animateurs, membres contributeurs ; jamais d'élève ni d'invité ; refusée pour une équipe confidentielle ou autour d'un élève (aucun espace partagé) ou terminée.
- **Projet** (`POST /espaces/projets` `{libelle}`) : réservé aux personnels ; le créateur en est l'animateur, les autres membres sont ajoutés nominativement (élèves sous R-ET12).
- Un non-animateur reçoit « introuvable » : on ne révèle pas la composition d'une classe ou d'une équipe.
- Migration 2644 complétée (index uniques classe/équipe, clés étrangères, fonction `ent_espace_membres_a` étendue, rôle le plus fort par personne). Les commandes de membres (ajouter, retirer, rôle, transfert) fonctionnent sur ces espaces.
- Pas fait : espaces `service`, `instance`, `delegues` ; ouverture aux élèves d'une classe à une date différée ; délégation d'animation.

## 7. Vérifications

Voir le message au pilote (résultats des tests de non-régression, CI de la PR).
