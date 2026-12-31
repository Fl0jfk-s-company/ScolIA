# Socle 49 (paie) — manques vérifiés du 29/12, lot B (RH1, RH2, RH4, RH6, RH7, RH17, RH19)

État : **implémenté, non compilé, non testé** (la compilation et les essais sont faits par la session principale).
Migrations 8105 à 8111. Aucun écran mobile.

## Fait

- **RH19** : contribution patronale sur rupture conventionnelle et mise à la retraite, ventilation de la part supra-légale au solde
  de tout compte ; paiement des organismes (préparer, valider par une autre personne, fichier de virement, payer, annuler,
  écriture en brouillard) avec écran web « Organismes ».
- **RH17** : écran de saisie des retours DSN.
- **RH1** : empreinte des IBAN salariés et contrôle des IBAN partagés, délégation de pouvoir, clé de sécurité remise, revue
  trimestrielle des consultations de rémunérations.
- **RH2** : autorisation de cumul d'un agent public avec échéance ; rupture refusée en période protégée sans avis juridique.
- **RH4** : nuits et astreintes de l'internat en variables, temps partiel thérapeutique avec reprise à signaler, arrêté refusé sans
  DPAE attestée (réglable).
- **RH6** : calcul des périodes de protection, délégation d'une échéance.
- **RH7** : attestation trimestrielle santé et sécurité (signée, puis reçue par une autre personne).

Écran web « Garanties » pour les points RH1 à RH7.

## Non fait

- **RH17, bordereau S21.G00.23 agrégé, bloc 79, versement DGFiP** : format officiel et codes de cotisation à valider par DSN-Val.
- **RH19, code DSN de la contribution de rupture** : non proposé (à saisir à l'écran DSN).
- **RH2, sanction en période protégée** : seule la rupture est bloquée ; la sanction n'est pas contrôlée (modèles disciplinaires
  en attente du juriste).
- **RH2, échéance de cumul** : signalée dans sa liste (60 jours), pas dans le tableau général des échéances.
- Mobile : rien de demandé.

## Règles à confirmer

- Taux de la contribution de rupture : 40 % (paramètre « saisi », à valider par une seconde personne).
- Ventilation de l'indemnité supra-légale (CSG seule, part soumise, part exonérée) : expert-comptable.
- Durées de protection après le fait (maternité et paternité 10 semaines, mandat 12 mois) : juriste.
- Rattachement des cotisations aux organismes : celui de la table DSN, tout le reste à l'URSSAF.
- Délégation de pouvoir : exigée seulement dès qu'une délégation est enregistrée (ou toujours, si coché).

## Essais ajoutés

- `ent-db/src/tests_paie_complements.rs` (labo) : `delegation_de_pouvoir_exigee_pour_signer`,
  `periode_protegee_bloque_le_licenciement`, `attestation_sst_signee_puis_recue_par_un_autre`,
  `organisme_prepare_puis_valide_par_un_autre`.
- Purs : `les_familles_suivent_la_table_dsn`, `protection_apres_le_fait`, `trimestres`, `rupture_supra_legale_ventilee`,
  `rupture_supra_legale_csg_seule_et_contribution_patronale` (`ent-paie`).

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
