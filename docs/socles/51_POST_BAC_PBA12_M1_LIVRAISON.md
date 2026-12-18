# Socle 51, lot PBA12-M1 : taxe d'apprentissage et participation au conseil de perfectionnement (modèle M1)

**Branche :** `claude/project-thread-g8ehjn` (même PR que les écrans du calendrier), sur ENT. **Migration :** **3035** (en fin de tableau, après 3039). **Droit :** `postbac.unites` (existant, aucun rôle par défaut ; aucune action nouvelle).
**Conception :** `LOTS_POSTBAC_PBA3_CONCEPTION.md` §12 (PBA11 et la partie M2 de PBA12 restent en attente de Q-PBA1). R-PBA38 : aucune donnée d'apprenant.
**État :** implémenté ; testé en local sur une base de labo (voir « Vérifié »). Non validé en recette, non prêt pilote.

## Livré
* **Taxe d'apprentissage** : campagne annuelle (une par année, 2024 à 2100) ; état **à déposer, déposée, habilitée ou refusée**, qui n'avance que dans un sens (décision définitive, pas de décision sans dépôt, pas de décision avant la date de dépôt) ; **versements annoncés** (entreprise, SIRET facultatif à clé de Luhn, unité bénéficiaire facultative, montant en centimes) puis **reçus une seule fois** ; un montant reçu différent de l'annonce est accepté et **montré** (écart), jamais corrigé ; bilan de campagne (annoncé, reçu, écart, en attente). Aucun versement sans campagne ouverte ni sur une campagne refusée. Rien ne se supprime (déclencheurs).
* **Conseil de perfectionnement** : réunion d'un CFA **partenaire actif d'une UFA de l'établissement** (sinon refus), objet, pièce du compte rendu, annulation (la réunion reste consultable, la date et le CFA ne se réécrivent pas) ; personnels convoqués avec leur qualité (représentant de l'UFA, enseignant, direction, autre), présence (présent, excusé, absent), figée après annulation.
* **Routes** (`ent-api/src/apprentissage_qualite.rs`) : `/apprentissage/taxe/campagnes[...]`, `/apprentissage/taxe/versements[...]`, `/apprentissage/conseil/reunions[...]`.
* **Web** `/web/apprentissage/qualite` : ouverture et suivi des campagnes (dépôt, décision), versements (annonce, réception, écart, bilan), réunions du conseil (création, convocation, présence, complément, annulation). Lien depuis `/web/apprentissage`.

## Mobile
Aucun : administration d'établissement (D-003).

## Limites connues (recommandations, non faites)
* **Instance du socle 46 :** le socle 46 (instances) n'est pas dans ENT ; la participation est donc portée par des tables propres (`ent_perfectionnement_*`), qu'il pourra référencer. Pas de convocation par message ni d'ordre du jour structuré.
* Pièces (accusé de dépôt, compte rendu) et identifiants (CFA, personne, unité) saisis par identifiant copié, sans téléversement ni recherche.
* Pas de lien avec la comptabilité analytique par formation (taxe reçue → socle 48) : le versement reçu n'écrit aucune écriture comptable.
* **À signaler à Florian (hors projet) :** la date limite SOLTéA pour 2027 (11 décembre 2026) est passée ; sans dépôt, l'habilitation vaudra pour 2028.
