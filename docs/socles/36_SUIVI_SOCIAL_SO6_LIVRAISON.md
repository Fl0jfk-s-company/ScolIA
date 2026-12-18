# Socle 36, lot SO6 : fonds social (livraison)

Conception : `36_SUIVI_SOCIAL.md` §14.6 (SOC-193 à SOC-203, SOC-317) ; R-SOC21 (commission anonymisée), R-SOC22 (remise neutre) ; CSOC-14, CSOC-16, CSOC-45. Niveau 1 : **toute opération exige l'attestation du DPO**.

## Livré (serveur, web)
| Point | Contenu |
|---|---|
| Migration 2727 | `ent_fs_exercice`, `ent_fs_demande`, `ent_fs_instruction`, `ent_fs_commission`, `ent_fs_commission_demande`, `ent_fs_decision`, `ent_fs_application` ; RLS ; ajout seul ; ratification d'une décision d'urgence posée une fois ; montants en centimes |
| Droits | `suivi.fonds_social.instruire` (assistante sociale, membre du cercle social), `.gerer` et `.decider` (direction), `.appliquer` (gestionnaire), `suivi.aide.demander` (titulaire) |
| Dépôt | un titulaire pour son enfant (autorité parentale active) ou l'assistante sociale pour une famille ; numéro anonyme `FS-année-rang` |
| Instruction | assistante sociale seule : tranche de ressources, composition du foyer, avis ; une fois |
| Commission | membres du cercle « commission » : dossiers **sans identité** (numéro, nature, montant, tranche, composition, avis) ; décision dans la limite des crédits (cantine / autres) |
| Urgence | le chef décide entre deux séances ; la commission ratifie ensuite (une fois) ; une décision d'urgence non ratifiée ne s'applique pas |
| Application | le gestionnaire voit l'identité à ce seul moment ; une application par décision ; la remise sur facture du socle 24 se rattache par `facture_ref` |
| Famille | voit l'état (déposée, en commission, décidée, appliquée) et le montant accordé, jamais l'instruction |
| Web | `/web/suivi/fonds-social` (budget, décisions à appliquer), `/web/suivi/aides` (demandes de la famille) |

## Hors du lot
Déclaration de lien d'un membre avec une famille (SOC-318, CSOC-15) ; pièces justificatives au coffre ; procès-verbal ; remise effective sur la facture et libellé neutre (liaison SO9 avec le socle 24, CSOC-16) ; écrans de saisie (dépôt, instruction, séance, décision) ; entretiens et démarches de l'assistante sociale (SOC-190, 191) ; information de la famille par enveloppe neutre (SOC-201) ; aide d'urgence cantine (SOC-317).

## Vérifications
Migration rejouée deux fois en PG16 ; ent-auth, registres, fusion, séparation de routes ; clippy `-D warnings` ; scénario labo `tests_suivi_so6.rs` (joué en CI de cluster).
