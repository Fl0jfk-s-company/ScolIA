# Socle 16 — lot M8a (élèves : gestes sur ses fils, encadrement, majorité) : livraison

Conception : `docs/socles/16_MESSAGERIE.md` §10, MSG-126, R-M12, CM-25, CM-33. Branche `claude/project-thread-whio6w`. Migration **4612**. Niveau : **implémenté et testé en local, non validé par Florian, non prêt pilote.**

## Déjà tenu avant ce lot (M2, M4)
Matrice élève et élève–élève fermé par défaut (R-M43, `msg_matrice.rs`), plage calme 20 h–7 h et vendredi–lundi (R-M20, R-M21), majorité (`appliquer_majorite_eleve`), boîtes C3 (M3).

## Fait
| Sujet | Où | Test |
|---|---|---|
| Rendre un fil muet pour soi : plus d'avis (famille et personnel), fil lisible ; un tiers : 404 | `msg_m8.rs`, `msg_repo.rs` (deux requêtes d'avis) | `m8_muet_ne_coupe_que_les_avis_du_participant` |
| MSG-126 : l'élève sort d'un fil d'équipe, de classe ou de délégués, jamais de la vie scolaire, de la famille ou d'une boîte ; un parent ne le fait pas pour lui | `sortir_du_fil_for_actor` | `m8_sortie_de_fil_seulement_d_equipe_classe_delegues` |
| Fil encadré adulte–élève mineur : mention permanente, aux seuls lecteurs | `encadrement_du_fil_for_actor` | `m8_fil_encadre_et_mention` |
| R-M12 : avertissement de rédaction (assiduité, notes, santé, discipline) pour un élève majeur ; détection déterministe, ne bloque pas | `alerte_redaction_majeur_for_actor`, `detecter_donnees_eleve` | `m8_alerte_de_redaction_a_la_majorite`, `m8_detection_deterministe` |

Routes (4) : `POST /messages/fils/{id}/muet`, `POST /messages/fils/{id}/sortir`, `GET /messages/fils/{id}/encadrement`, `POST /messages/fils/{id}/alerte-redaction`.

## Vérifications
Tests M8a (5) et gardes de lecture de la messagerie verts en local ; `cargo check -p ent-api --features labo` vert. Suite complète d'ent-db, clippy et séparation d'ent-api non exécutés ici (mémoire) : à la CI.

## Ce qui n'est PAS fait (M8b)
1. **Fils de classe et de délégués animés** : il n'existe aucune table des délégués élus, et un fil de classe n'a pas d'élève unique (`ent_msg_fil.eleve_id` est obligatoire) ; à concevoir avec le socle 5. Le geste de sortie est prêt pour ces natures (testé sur un fil posé en base).
2. **Discrétion MSG-128** (écrire à la CPE, l'infirmerie, le psychologue sans trace côté famille) : parcours court non écrit.
3. **Indicateur de vigilance** adulte–mineur (R-M23) : M10.
4. Le « muet » n'agit que sur les avis lus par `destinataires_famille_fil` et `personnels_a_prevenir` ; les avis émis par d'autres chemins ne le relisent pas encore.

## M10a (suite, migration 4613) : indicateur de vigilance (R-M23, MSG-228, CM-27)
Table `ent_msg_referent` (désignation par la direction, historique conservé ; +1 RLS, +1 registre). `vigilance_for_actor` : pour chaque couple adulte–élève **mineur** d'un fil individuel (hors boîte, hors C3), les **signaux** `frequence_elevee` (≥ 10 messages en 30 jours), `hors_plage` (≥ 3 hors 7 h–20 h ou week-end), `aucun_lien_avec_l_eleve` (pas de droit `suivi.eleve`), `fil_ouvert_par_l_adulte` ; rendu à partir de 2 signaux, **jamais un score ni un texte**. Réservé au référent désigné : ni l'adulte, ni l'élève, ni la direction du seul fait de son rôle. Routes : `GET /messagerie/vigilance`, `POST` et `DELETE /messagerie/vigilance/referents/{user_id}`. Test `m10_indicateur_visible_du_seul_referent_et_sans_contenu`. Non fait : journal des consultations de l'indicateur (à ajouter avec la supervision M10b), seuils paramétrables par l'établissement.

## M9a (suite, aucune migration) : départ d'un personnel (MSG-182, §11.2)
`proposer_redistribution_depart_for_actor` (lecture) puis `redistribuer_fils_depart_for_actor` (direction seulement) : le successeur (personnel) devient participant `successeur`, le partant sort avec le motif `depart`, un message système neutre (prénom et initiale, jamais le motif) est ajouté, les fils internes du partant sont clos. Fils de boîte, gelés et C3 jamais touchés ; l'exécution est reprenable. Événement `messagerie.fils_redistribues` (deux nombres). Routes : `GET /messagerie/departs/{user_id}/fils`, `POST /messagerie/departs/{user_id}/redistribuer`. Test `m9_depart_redistribue_les_fils_et_reste_neutre`. **Non fait** : branchement automatique à l'exécution du départ du socle 6 (`ent_agent_depart`), suppléance (§11.2, port du socle 6 à lire), réponse d'absence (socle 15), « mes établissements ». Aucun avis n'est émis aux familles.

## M11a — conservation et droit d'accès (§15)
**Codé et testé** (`msg_m11.rs`, `tests_messagerie_m11.rs`, migration 4614, 4 routes) :
- Clôture des fils famille, élève et carnet au départ de l'élève (direction) ; un fil gelé reste gelé.
- Lot d'élimination : fils clos échus (3 mois ; 12 mois pour interne, équipe, système, carnet), jamais gelé, C3 ni boîte, jamais deux lots vivants pour un fil. Le visa (référence du service d'archives) est obligatoire ; au visa, un fil gelé depuis la proposition sort du lot (le gel prime), un lot vidé est annulé.
- Export personnel (RGPD art. 15) : les fils où le compte participe, pendant sa participation, **et que l'écran lui montre** (même contrôle de lecture, `ent_msg_fil_lisible` : lien ou participation suspendus, rien n'est exporté) ; messages retirés et messages différés non remis exclus ; auteurs tiers « autre participant », personnels par prénom et initiale, C3 exclu.

**À décider** : l'accès d'un responsable suspendu à ses échanges antérieurs (droit d'accès RGPD) ; il se traite hors libre-service, par l'établissement.

**Non fait** : la destruction physique d'un lot visé (une quinzaine de tables dépendantes, pièces du stockage objet, versement préalable au dossier MSG-149), le PDF de l'export, le délai d'un mois et le parcours du socle 27, l'export des élèves sans fiche personne, les durées paramétrables par établissement (valeurs en dur, hypothèses Q-M10 à valider avec le DPO), le refus d'effacement motivé.

## M10b — gel et levée du gel (MSG-224, MSG-225)
**Codé et testé** (`msg_m10b.rs`, migration 4615, 2 routes `POST` et `DELETE /messagerie/fils/{id}/gel`) : gel par la direction ou la CPE (la CPE sur un fil qu'elle lit, 404 uniforme sinon), motifs en codes, idempotent ; levée par la direction seulement avec motif en code, état d'avant rendu ; historique conservé ; événements `messagerie.fil_gele` et `messagerie.gel_leve`. Le gel est respecté par la redistribution (M9a), la clôture au départ et les lots d'élimination (M11a) ; dans un fil gelé, l'auteur ne corrige ni ne retire son message (409, M4) et le carnet ne reçoit aucun mot (409, M7).
**Non fait** : refus d'annuler un message différé non remis dans un fil gelé, liste des fils gelés (MSG-252), signalement (MSG-220, 221), traitement (MSG-222), retrait de modération (MSG-223), restriction (MSG-226), supervision motivée (MSG-227), export pour plainte (MSG-231).

## M10c — signalements (MSG-220, MSG-222, MSG-230)
**Codé et testé** (`msg_m10c.rs`, migration 4616, 3 routes) : tout participant signale un fil ou un message en un geste (404 uniforme hors fil, motif en code, sans doublon) ; `harcelement` et `maltraitance` gèlent le fil aussitôt et la réponse rappelle le 3018 ou le 119 ; aucun avis automatique à la famille ; la direction liste les signalements ouverts (sans contenu) et les traite (`classe`, `gel`, `transmis`).
**Non fait** : prévenir le référent harcèlement (tâche), masquage du message pour la victime (CM-29), signalement d'un comportement par un personnel (MSG-221), retrait de modération (MSG-223), restriction (MSG-226), supervision (MSG-227), affichage du 3018 et du 119 côté interface.
