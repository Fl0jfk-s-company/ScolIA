# Socle 48 — lot CG6b : notes de frais

**Niveau : implémenté (serveur, API, client et écran web) et testé en local sur PostgreSQL 16 (tests `ent-db` et `ent-api`, tests unitaires de l'écran). Non validé par Florian, pas prêt pilote.**

## Livré
- **Migration 3101** : `ent_cg_note_frais` (+ `_ligne`, `_decision`, `_reglement`, `_bareme`, `_parametre`) et `ent_cg_agent_tiers`. États `brouillon → soumise → validee → comptabilisee → payee`, avec `a_completer`, `refusee`, `annulee` ; jamais supprimée (R-CG19). Lignes figées après soumission (déclencheur), décisions et règlement en ajout seul, valideur différent de l'agent par contrainte (R-CG23).
- **Circuit** (`comptabilite_notes_frais.rs`) : l'agent (`achats.demander`) saisit et soumet ; le responsable (`achats.valider`) valide ; la direction (`budget.voter`) valide en plus au-delà du plafond de note, ou seule (une autre personne) quand l'agent est lui-même de la direction (R-CG46) ; le comptable (`comptabilite.saisir`) comptabilise ; le règlement (`paiements_fournisseurs.valider`) solde. Personne ne valide, ne comptabilise ni ne rembourse sa propre note.
- **Barème kilométrique paramétré** : indemnité = d × a (jusqu'à d1), d × b + c (jusqu'à d2), d × e au-delà, **cumul annuel par agent** (kilomètres des notes déjà soumises), rechiffré à la soumission. Barème de l'année créé au premier usage (valeurs fiscales des véhicules, **à confirmer par l'expert-comptable [NV]**, marquées « à confirmer »), recopié d'une année sur l'autre, modifiable ligne par ligne (`comptabilite.parametrer`).
- **Plafonds** : une ligne au-dessus du plafond de ligne exige un motif de dérogation ; au-dessus du plafond de note, la direction valide aussi ; ancienneté maximale d'une dépense. Justificatif (objet du socle 7) obligatoire pour toute dépense à la soumission, pas pour les kilomètres.
- **Comptabilité** : tiers « personnel » de l'agent (`S000012`, collectif 421000, jamais de nom, R-CG21) créé au besoin ; écriture d'achat validée dans la foulée (charge TTC si TVA non récupérable, D-048) ; écriture de règlement (débit 421, crédit 512). Schémas `note_frais` et `reglement_note_frais`.
- **R-CG54** : une note n'est visible que de son agent, du valideur et du comptable (la direction seulement à son étape) ; ailleurs elle est « introuvable » ; chaque consultation par un autre que l'agent est journalisée (CGA-281) ; la direction a des **totaux par personne**, jamais le détail.
- API `/comptabilite/notes-frais/*`, client `ent-web-api`, écran `/web/comptabilite/notes-frais` (saisie, files du valideur, du comptable et du règlement, totaux, barème), entrée de navigation.

## Écart assumé avec la fiche
- La fiche prévoyait `note_frais_id` dans `ent_cg_paiement`. La table livrée en 2972 lie chaque paiement à une ligne de lot et à une facture (non nulles) : plutôt que de la défaire, le remboursement a sa table (`ent_cg_note_frais_reglement`).

## Hors lot
- **Virement de remboursement** : l'IBAN des agents n'est pas conservé par la comptabilité ; le règlement consigne le moyen, la référence et l'écriture. Un lot SEPA de remboursement viendra avec CG7 si le comité le demande.
- Régularisation de TVA non récupérable, avoirs partiels et imputations multiples (autres volets de CG6b), mobile (aucune carte prévue dans `LOTS_MOBILE_ET_ECRANS_A_CONCEVOIR.md`).

## Limites connues (contre-revue indépendante)

Corrigé après revue : brouillons invisibles aux tiers (R-CG54), verrous contre les créations concurrentes (barème, tiers « personnel »), CHECK « personne ne comptabilise sa propre note », rejet d'une ligne dont le hors-taxe tombe à 0.

Restent **proposés, non implémentés** : extourne d'une note déjà comptabilisée ; blocage de la comptabilisation tant que le barème livré est « à confirmer » ; recalcul du niveau « direction » si les droits de l'agent changent entre soumission et validation ; réponse NotFound uniforme pour les actions (valider, refuser, régler) sur une note invisible.

## Corrections avant versement (2026-12-22)

- **Justificatif** : une ligne n'accepte qu'un fichier déposé par l'agent lui-même (geste `note_frais_modifiee` / `justificatif_depose` sur l'objet), et le même contenu (empreinte) ne sert qu'à une note, hors notes refusées ou annulées. La route de dépôt écrit ce geste dans la même transaction que l'objet. Test `cg6b_justificatif_propre_et_unique`.
- **Exercice clos ou absent** à la date de la dépense : l'écriture est datée du jour de comptabilisation, `date_piece` garde la date de la dépense. Test `cg6b_depense_hors_exercice_comptabilisee_au_jour`.
- **Dépôt et consultation** : `POST /comptabilite/notes-frais/justificatifs` (`achats.demander` ; antivirus à échec fermé, PDF désarmé, JPEG nettoyé) et `GET /comptabilite/notes-frais/{id}/lignes/{ligne}/justificatif/lien` (lien court, visibilité de la note, consultation journalisée). Écran web : choix du fichier et « Voir le justificatif ». Test `cg6b_depot_du_justificatif`. Mobile : PR 721.
