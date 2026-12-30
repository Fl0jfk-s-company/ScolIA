# Socle 48, vérification du 29-12, lot D : CG3a, CG5, CG7a, CG7b, CG11, CG16b

**État : implémenté, non compilé, non testé.** La compilation et les essais sont faits par la session principale.

## Fait

- **CG3a** (migration 8125) : demande d'achat partagée entre collègues, auteur de chaque ligne, import d'un panier ou devis collé (tout ou rien, aperçu). Web ; Android et iOS : ajout d'un article à une demande partagée.
- **CG5** (8126) : collision d'IBAN fournisseur avec salariés et payeurs (levée à deux), déclaration d'intérêts et commandes signalées, chaîne de suppléance, reprise attestée d'un IBAN ; au web, pose et désactivation des catégories d'achat, liste des doublons.
- **CG7a** (8127) : structure réduite avec revue mensuelle signée, avis de paiement au fournisseur, avis aux valideurs à chaque validation de lot.
- **CG7b** (8127) : montant en devise et taux déduit du relevé, sur dépense ou avance de régie et ligne de note de frais.
- **CG11** (8128) : répartition analytique automatique à la validation, indicateur `finances.charges` au pilotage, emploi des contributions, saisie des unités d'œuvre au web.
- **CG16b** (8129) : dossier des procédures généré et versionné par exercice.
- **Web** : `/web/comptabilite/complements` (« Contrôles comptables » dans le menu), chaque section selon les droits.
- **Essais** (`tests_comptabilite_complements`, feature `labo`) : `cg3a_demande_partagee_et_import`, `cg5_interets_et_suppleance`, `cg7a_reglage_et_revue`, `cg11_regles_analytiques`, `cg16b_dossier_des_procedures` ; essais purs `montants_colles_sans_flottant`, `devis_colle_avec_entete_ttc_et_rejets`, `mois_saisi_donne_le_premier_jour`.

## Non fait, et pourquoi

- Import de devis : texte collé seulement (pas de PDF ni d'extraction automatique).
- Devise : aucune écriture d'écart de change (comptes 666/766) ; à confirmer avec l'expert-comptable.
- Pilotage : seul le total des charges est publié.
- R-CG45 : alerte seulement (moins de deux valideurs), aucun blocage. R-CG46 (le président valide les demandes du chef d'établissement) : non fait.
- Collision d'IBAN : alerte sans blocage du paiement (voulu) ; pas d'essai automatisé (il faut un salarié ou un mandat scellé).
- Mobile : pas de gestion des contributeurs ni d'import.
- Un contributeur voit encore des boutons « soumettre » ou « annuler » que le serveur refuse.
- Avis aux fournisseurs : file d'envoi de l'accueil public (`ent_accueil_public_envoi`, purgée à 30 jours).
- Règles analytiques : elles valent pour les écritures validées ensuite, pas pour le passé.
- Pas d'essai automatisé de la signature de la revue ni de l'attestation d'IBAN.

## Vérification après assemblage (29/12)

Les mentions « non compilé » ci-dessus datent de la rédaction. Ensuite, serveur, API et web (`ssr`) compilés ; essais ciblés de la base et essais de séparation et de contrat de l’API verts sur base locale neuve. Non vérifié : essais unitaires de `ent-api` et du web (mémoire), compilation `hydrate` (wasm), Android, iOS, navigateur.
