# Socle 51 : financement du CFA (PBA11) et restes de PBA6, PBA7, PBA12

**Date :** 2026-12-28. **Branche :** `claude/project-thread-02drvn`. **Migration :** 7910. **Droits nouveaux (aucun rôle par défaut) :**
`apprentissage.financement`, `apprentissage.certifier`.

## Choix pris (à corriger si besoin)
* Q-PBA1 (M1 ou M2) n'est pas tranchée, mais elle ne bloque pas le code : le modèle est porté par le contrat. Seuls les contrats de
  source `scolia` sont financés ; en M1, rien de ceci ne s'active.
* Aucun montant codé : barèmes (NPEC) saisis, participation de l'employeur saisie au cas par cas.
* Réglables : répartition 40/30/20/10, mois des 2e et 3e échéances (6 et 9, soit les septième et dixième mois), durée d'une journée
  en centre (7 h), délai d'aperçu de l'apprenti (24 h).
* Décret n° 2025-585 : contrat de moins d'un an, une avance de 50 % puis le solde ; après rupture d'un contrat signé depuis le
  1er juillet 2025, paiement au jour (avant : mois entamé).
* Maintien après rupture : six mois au plus, sans dépasser la fin prévue du contrat (choix prudent), la dernière épreuve, le départ
  ou le contrat suivant.

## Livré
* Barèmes versionnés, prise en charge au prorata des jours, échéancier, date limite du solde, facturation à l'unité ou d'un geste,
  PDF figé à l'émission, règlements et leur annulation, rejets, recalcul après rupture ou avenant, participation de l'employeur.
* Maintien en formation après rupture, avec financement et certificat prolongés.
* Heures réalisées et certificats signés ; le solde exige des certificats couvrant tout le contrat.
* Écritures comptables (socle 48) des factures, avoirs, règlements et annulations, par le rattrapage des faits (produit 706600,
  tiers « client » pour l'OPCO et chaque employeur).
* Récapitulatif hebdomadaire à l'employeur, sans motif : semaine écoulée seulement, vu et contestable par l'apprenti (web API,
  Android, iOS), validé par le personnel, rectificatif si l'appel est corrigé ensuite, lisible par le lien du maître d'apprentissage.
* Attestation de présence en entreprise préremplie (PBA-270), apprentis sans employeur, réclamations, fichiers de travail SIFA et
  bilan pédagogique et financier.
* Web : `/web/apprentissage/financement` ; page sans compte du maître d'apprentissage `/web/maitre-apprentissage/{jeton}`
  (assiduité validée, visites à confirmer, entretiens à signer, livret à lire et compléter).

## Non fait
* Rien n'est envoyé à l'OPCO ni à l'administration.
* Formats officiels SIFA et BPF non lus : les fichiers sont des exports de travail.
* Récapitulatif : pas de dates d'évaluation à venir, pas d'envoi par message, pas de copie aux titulaires d'un apprenti mineur
  (S-5115).
* Enquêtes de satisfaction (PBA-252, à faire avec les formulaires du socle 18), retrait de `statut_apprenant` (décision E8).
