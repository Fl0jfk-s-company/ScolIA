# Socle 49 (paie) — livraison des lots RH2c, RH23, RH24, RH25 : compléments du contrat, régimes d'engagement, états aux payeurs externes, contrats de l'EPLE

Migrations 2983 (RH2c), 3061, 3062, 3063 (seconde plage paie, `LOTS_PAIE_FICHES_CODE.md` §13). 12 tables RLS. La migration 2983 est ajoutée **après** 3061 dans `migrate.rs` (règle 38) et porte la liste complète des gestes du journal RH. Code : `paie_rh23.rs`, `paie_rh24.rs`, `paie_rh25.rs` ; types dans `ent-types::paie_rh` ; 5 droits nouveaux, aucun par défaut (`rh.regime.lire`, `rh.regime.confirmer`, `rh.payeur.parametrer`, `rh.etat.arreter`, `rh.public.gerer`). Tests : `tests_paie_rh2c` (5), `tests_paie_rh23` (4), `tests_paie_rh24` (4), `tests_paie_rh25` (3) et des tests purs dans chaque module.

## RH23 — régime d'un engagement (§36.4)
- Chaque engagement du socle 6 reçoit un régime : juridique, payeur, traitement (`paie`, `suivi_etat`, `suivi`, `rien`). **Proposé par déduction** (`deduire_regime`, nature + employeur) puis **confirmé ★** ; une nature à préciser n'est jamais devinée.
- Changement à une date : l'ancien est clos la veille, le nouveau est confirmé d'emblée ; un régime confirmé ne se réécrit ni ne se supprime (déclencheur).
- **R-RH81** : aucune paie pour un agent public, territorial, volontaire ou bénévole (contraintes) ; la paie exige l'organisme de gestion (V1) ; **aucune rémunération** si tous les régimes en vigueur de l'agent à la date d'effet sont sans paie (déclencheur sur `ent_rh_remuneration`, refus propre `Invalide` dans `rh_fixer_remuneration_a`). Sans régime déclaré, la rémunération reste permise : le calcul exigera un régime confirmé (RH12c).
- Vues : « mes engagements » (sans montant), revue annuelle (sans régime, à confirmer), effectifs par régime masqués sous `K_STANDARD` (R-RH25), sans total.

## RH24 — états mensuels vers les payeurs (§36.5)
- Payeurs avec format et jour limite ; état préparé **depuis les absences validées du socle 15** des engagements « suivi + état » chez ce payeur ; la nature est réduite à une catégorie non médicale (une maladie ressort `absence`) ; lignes saisies (liste fermée).
- Contrôles (état vide, engagement sans régime, contrat échu, service fait disparu du mois précédent) puis **arrêt ★** avec empreinte SHA-256 ; état et lignes gelés par déclencheurs ; remise puis accusé ; **état rectificatif** (rang + 1, lié, lignes reprises).
- Retard (R-RH86) : état non remis après le jour limite **du mois suivant** (hypothèse à confirmer avec le payeur) ; `rh_agents_etat_en_retard_a` rend les utilisateurs concernés pour que l'appelant les prévienne.
- L'agent voit son état avant arrêté et le conteste ; la gestion répond.

## RH25 — contrats de l'EPLE (§36.3 PU-3 à PU-7)
- Suivi d'AED, AESH, PEC, vacation : autorisation du CA (référence + date, exigée pour AED et PEC), PV d'installation, 1 607 h, crédit de formation, **cap de six ans** calculé (AED, AESH), CDI proposé, tuteur et bilan d'un PEC, AESH par élève (heures, sans chevauchement, aucune colonne médicale testée au schéma).

## RH2c — compléments du contrat (§9, RR-09)
- **Recrutement minimal** (`rh.recruter`) : postes, candidats (identité et contact seulement, trace sans identité), décision unique, **purge à `purger_le`** (un an par défaut, deux ans au plus).
- **DPAE attestée** (`rh.dossier.gerer`) : l'accusé est saisi, jamais déposé par ScolIA ; une par contrat signé, en ajout seul ; `tardive` si postérieure au début ; liste des DPAE manquantes (tâche bloquante).
- **Titres de séjour** : type, validité, échéance, **jamais le numéro** ; paliers J-90, J-30, échu ; le titre le plus récent d'un salarié fait foi.
- **Requalification (CRH-08)** : alerte sur une chaîne de CDD. **Seuils [NV]** (3 CDD successifs à 31 jours d'écart au plus ; 18 mois cumulés) : constantes nommées de `paie_rh2c.rs`, à valider avec le juriste (Q-RH5).
- **Registre unique du personnel** (`rh.registre.lire`, lecture journalisée) **dérivé** des contrats signés (jamais saisi deux fois), conservé cinq ans après la sortie. Mentions D1221-23 absentes du dossier (nationalité, naissance, emploi) : à compléter par un lot du dossier.
- **Lien d'embauche** nominatif à usage unique : jeton `établissement.secret`, seule l'empreinte SHA-256 est stockée, rejeu, expiration et jeton falsifié rendent le même refus ; l'ouverture est journalisée au nom de l'émetteur (le candidat n'a pas de compte).

## Hors lot
Génération des documents (contrat, avenant) et signature électronique du socle 7 (RH2c), dépôt des pièces par le lien d'embauche (RH1B les porte), PDF signé et dépôt en objet de l'état (socle 7), import de contrats du mutualisateur (RHP-369), lien vers la délibération du socle des instances (46, non codé : référence saisie), plages discontinues d'absence, routes HTTP et écrans (RH-W), notification poussée du retard. Questions ouvertes : jour limite exact par payeur, AED en CDI (rectorat) et contrat simple (Q-RH42).
