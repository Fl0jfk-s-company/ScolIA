# Socle 38, lot EX12 : inscriptions nationales — livraison

Conception : `38_EXAMENS.md` §13.1 à §13.3 ; EXA-320 à 327 ; RG-X09, R-EX22.

## Ce qui est fait
**Migration 2771** : `ent_exa_inscription`, `_option`, `_confirmation`, `_signature`, `_correction` (RLS, gardes SQL).
- **Préparation** (EXA-320) par la gestion : une inscription par élève et par examen national et par année (une seule vivante), série, spécialités, options, langues, EPS. **Liste de contrôle** (EXA-321) : INE absent, naissance absente, série absente, aucune option (bac général et technologique).
- **États déclarés** (R-EX22, rien n'est transmis à Cyclades) : préparée, saisie déclarée (EXA-322), confirmation déposée (EXA-323, référence d'objet et empreinte SHA-256, contenu figé), signée, déposée dans Cyclades déclarée (EXA-326). Retrait avec motif, définitif. Les options ne changent plus après la confirmation ; « reprendre » repasse en saisie après une correction.
- **Signature simple** (EXA-324) : le candidat signe ; **mineur**, un titulaire au moins signe aussi ; **majeur**, il signe seul et ses parents n'ont ni la main ni la vue. Une signature porte sur **une version** de la confirmation : une nouvelle version demande de nouvelles signatures. Signatures en ajout seul. Le dépôt dans Cyclades est refusé tant que la dernière version n'est pas signée (garde SQL).
- **Non signées** (EXA-325) : liste avec la date limite du calendrier (`confirmation_limite`) et le retard ; **relance ciblée** (événement par élève).
- **Corrections** (EXA-327) : demande de la famille ou du majeur, traitée une fois par le secrétariat avec une réponse.
- Événements `inscriptions.saisie_declaree`, `.confirmation_a_signer`, `.confirmation_signee`, `.rappel_signature`, `.deposee_cyclades`.

**Routes** : 15. **Droits** : `examens.session_gerer` pour la gestion ; élève et titulaires pour « mes inscriptions », la signature et la demande de correction, avec lien contrôlé côté base (même réponse « introuvable » pour un tiers).

## Choix par défaut (D-069)
1. Un seul titulaire suffit pour un mineur (Q-EX10 reste ouverte : les autres titulaires voient l'état).
2. Aucun aménagement ni pièce médicale n'est joint (R-EX11) ; le dépôt du PDF lui-même (socle 7) et la signature qualifiée ne sont pas branchés.
3. Pas de rappel automatique à J-2 (planificateur) : la relance est un geste.
4. Pas de règle de cohérence série/spécialités codée (non vérifiée, `38_EXAMENS.md` §5).
