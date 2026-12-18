# Socle 51, lot PBA12-M1 : taxe d'apprentissage et participation au conseil de perfectionnement (modèle M1)

**Branche :** `claude/project-thread-g8ehjn` (même PR que les écrans du calendrier), sur ENT. **Migration :** **3035** (en fin de tableau, après 3039). **Droit :** `postbac.unites` (existant, aucun rôle par défaut ; aucune action nouvelle).
**Conception :** `LOTS_POSTBAC_PBA3_CONCEPTION.md` §12 (PBA11 et la partie M2 de PBA12 restent en attente de Q-PBA1). R-PBA38 : aucune donnée d'apprenant.
**État :** implémenté ; testé en local sur une base de labo (voir « Vérifié »). Non validé en recette, non prêt pilote.

## Livré
* **Taxe d'apprentissage** : campagne annuelle (une par année, 2024 à 2100) ; état **à déposer, déposée, habilitée ou refusée**, qui n'avance que dans un sens (décision définitive, pas de décision sans dépôt, pas de décision avant la date de dépôt) ; **versements annoncés** (entreprise, SIRET facultatif à clé de Luhn, unité bénéficiaire facultative, montant en centimes) puis **reçus une seule fois** ; un montant reçu différent de l'annonce est accepté et **montré** (écart), jamais corrigé ; bilan de campagne (annoncé, reçu, écart, en attente). Aucun versement sans campagne ouverte ni sur une campagne refusée. Rien ne se supprime (déclencheurs).
* **Conseil de perfectionnement** : réunion d'un CFA **partenaire actif d'une UFA de l'établissement** (sinon refus), objet, pièce du compte rendu, annulation (la réunion reste consultable, la date et le CFA ne se réécrivent pas) ; personnels convoqués avec leur qualité (représentant de l'UFA, enseignant, direction, autre), présence (présent, excusé, absent), figée après annulation.
* **Routes** (`ent-api/src/apprentissage_qualite.rs`) : `/apprentissage/taxe/campagnes[...]`, `/apprentissage/taxe/versements[...]`, `/apprentissage/conseil/reunions[...]`.
* **Web** `/web/apprentissage/qualite` : ouverture et suivi des campagnes (dépôt, décision), versements (annonce, réception, écart, bilan), réunions du conseil (création, convocation, présence, complément, annulation). Lien depuis `/web/apprentissage`.

* **Après contre-revue :** seules les personnes qui ne représentent ni un élève ni un responsable d'élève sont convocables (R-PBA38) ; un versement déjà annoncé (même verseur, même référence) est refusé ; l'auteur du dépôt, de la décision, de la réception et de l'annulation est enregistré ; le déclencheur d'habilitation interdit de sauter une étape et de réécrire le dépôt ; décision et annulation demandent une confirmation.

## Socle 46 versé dans la même PR
La PR 549 (socle 46, instances et délégués, DEM0 et DEM1 : migrations 2920 à 2922, écrans web, lecture mobile) a été fusionnée dans cette branche : six conflits résolus (catalogue d'actions via `catalogue_actions!`, registres mobiles, exports web), ordre d'affichage mobile de « Instances » passé de 197 (pris par Orientation) à 147 (libre dans ENT et les PR mobiles 632 à 646). La 549 devient un doublon de cette PR.

## Mobile
Aucun : administration d'établissement (D-003).

## Vérifié
Migration jouée deux fois sur un Postgres local (rejouable) et ses déclencheurs essayés à la main ; `cargo check` d'`ent-db` et d'`ent-api` ; web : 21 tests apprentissage, clippy `-D warnings`. **Non vérifié ici :** les 2 tests `tests_postbac_pba12` d'`ent-db` (la compilation du crate de test dépasse la mémoire du poste), ils tournent à la CI.

## Limites connues (recommandations, non faites)
* Pas de versement doublon détecté sans référence ; le droit `postbac.unites` ouvre aussi la taxe (pas d'action dédiée) ; dates par défaut des écrans prises sur l'horloge du navigateur (comme les autres écrans).
* **Rattachement à une instance du socle 46 (fait) :** une réunion peut citer une instance (migration 3035 dépend de 2921) ; « Convoquer les membres de l'instance » convoque d'un geste les titulaires et suppléants en mandat à la date de la réunion, hors apprenants et responsables d'élèves (comptés comme ignorés). L'instance ne se change plus après coup.
* **Ancienne limite (levée) :** instance du socle 46 : le socle 46 (instances) n'est pas dans ENT ; la participation est donc portée par des tables propres (`ent_perfectionnement_*`), qu'il pourra référencer. Pas de convocation par message ni d'ordre du jour structuré.
* Pièces (accusé de dépôt, compte rendu) et identifiants (CFA, personne, unité) saisis par identifiant copié, sans téléversement ni recherche.
* Pas de lien avec la comptabilité analytique par formation (taxe reçue → socle 48) : le versement reçu n'écrit aucune écriture comptable.
* **À signaler à Florian (hors projet) :** la date limite SOLTéA pour 2027 (11 décembre 2026) est passée ; sans dépôt, l'habilitation vaudra pour 2028.
