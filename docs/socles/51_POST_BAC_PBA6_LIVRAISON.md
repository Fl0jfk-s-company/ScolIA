# Socle 51, lot PBA6 (partie calendrier d'alternance) : livraison

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pba6`, **empilée sur la PR 404** (PBA1 : le lieu attendu lit le statut daté). À rebaser sur ENT quand la 404 est versée. **Migration :** **3027** (fin de `MIGRATIONS`, règle 38). **Droit :** `apprentissage.calendrier` (aucun rôle par défaut). Serveur seulement, pas prêt pilote.
**Conception :** `51_POST_BAC_APPRENTISSAGE.md` §13.1, §20.5 ; R-PBA10, R-PBA3.

## Livré
PBA-170 `alternance_creer` (un calendrier par groupe et année, version 1) et `rythme_en_semaines` (générateur de rythme régulier, semaines lundi à vendredi) ; PBA-171 `alternance_exception` (motif obligatoire) ; PBA-172 `alternance_publier` (figé par la base) et `alternance_nouvelle_version` (copie, une version en préparation à la fois ; la plus haute version publiée l'emporte) ; PBA-173 `alternance_taux_centre` (en jours, seuil 25 % par défaut, congés exclus) ; PBA-174 `alternance_lieu_a` : seuls les apprentis (statut daté au jour du fait) suivent le calendrier, l'exception prime, sans ligne ou sans calendrier publié l'élève reste attendu (`attendu_en_centre`).

## Hors du lot
Heures réalisées, information de l'employeur, attestations, titulaires d'un apprenti mineur (contrat, PBA7), fermeture du centre (R-PBA15), taux en heures, branchement de l'appel et de l'emploi du temps, événements, écrans. Compte RLS : +3 ; catalogue d'actions : +1.
