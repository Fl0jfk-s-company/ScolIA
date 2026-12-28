# Socle 51 : financement du CFA (PBA11) et restes de PBA6, PBA7, PBA12

**Date :** 2026-12-28. **Branche :** `claude/project-thread-02drvn`. **Migration :** 7910. **Droits nouveaux (aucun rôle par défaut) :**
`apprentissage.financement`, `apprentissage.certifier`.

## Choix pris (à corriger si besoin)
* Q-PBA1 (M1 ou M2) n'est pas tranchée, mais elle ne bloque pas le code : le modèle est porté par le contrat. Seuls les contrats de
  source `scolia` sont financés ; en M1, rien de ceci ne s'active.
* Aucun montant codé : barèmes (NPEC) saisis, participation de l'employeur saisie au cas par cas.
* Réglables : répartition 40/30/20/10, mois des 2e et 3e échéances (4 et 8 par défaut, **à vérifier sur les textes**), durée d'une
  journée en centre (7 h), délai d'aperçu de l'apprenti (24 h).

## Livré
* Barèmes versionnés, prise en charge au prorata des jours, échéancier, facturation à l'unité ou d'un geste, PDF, encaissements,
  rejets, recalcul après rupture ou avenant (solde ou avoir), participation de l'employeur.
* Heures réalisées (calendrier d'alternance moins minutes manquées) et certificat de réalisation signé, PDF ; le solde l'exige.
* Récapitulatif hebdomadaire à l'employeur, sans motif : vu et contestable par l'apprenti (web API, Android, iOS), validé par le
  personnel, lu par le maître d'apprentissage par son lien.
* Apprentis sans employeur, registre des réclamations, fichiers de travail SIFA et bilan pédagogique et financier.
* Web : `/web/apprentissage/financement`.

## Non fait
* Aucune écriture comptable (socle 48) à l'émission ou à l'encaissement ; rien n'est envoyé à l'OPCO.
* Maintien des versements jusqu'à 6 mois après une rupture : non calculé (se saisit par un recalcul après le nouveau contrat).
* Formats officiels SIFA et BPF non lus : les fichiers sont des exports de travail.
* Récapitulatif : pas de rectificatif après validation, pas de dates d'évaluation à venir, pas d'envoi par message, pas de copie
  aux titulaires d'un apprenti mineur.
* Attestation employeur de présence en entreprise (PBA-270), enquêtes de satisfaction (PBA-252, à faire avec les formulaires du
  socle 18), retrait de `statut_apprenant` (décision E8).
