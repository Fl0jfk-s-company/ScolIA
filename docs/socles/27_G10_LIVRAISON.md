# Socle 27 — lot G10, partie établissement : réquisitions et fin de contrat (livraison)

État : **implémenté, testé en local** (3 tests sur base + garde-fous), non validé par Florian, non prêt pilote. Empilé sur G8. Migration **2553** (celle que la conception réserve à G10), posée en fin de tableau (règle 38).

| RGP | Contenu | Où |
|---|---|---|
| 293, CL27-25 | Registre des réquisitions : pièce de la réquisition **toujours jointe**, référence unique, objet visé **gelé** (motif `requisition`), remises tracées en ajout seul, clôture motivée qui lève son seul gel | `conservation_fin.rs` |
| 290 | Fin de contrat annoncée (suite de `etablissement.contrat_termine`, socle 28), export final vérifié par référence de manifeste | idem |
| 291 | Suppression approuvée par **deux personnes distinctes** (fiches), droit `conservation.fin_contrat.approuver` (rôle D-017, jamais par défaut) ; exécutée par le port `SuppresseurEtablissement` à la date convenue ; garde aussi en base (trigger) | idem, migration 2553 |
| R-RG24, CL27-61 | Archives définitives et catégories à visa : suppression refusée tant qu'elles ne sont pas **remises** (établissement repreneur ou service d'archives) | idem |
| 292 | Attestation (calculée avant la suppression) avec la **mention des sauvegardes** (35 jours, 12 mensuelles) | idem |

Droits : `conservation.requisition.gerer` et `conservation.fin_contrat.preparer` à la direction ; `conservation.fin_contrat.approuver` à personne par défaut.

## Hors de ce lot (couche plateforme, à faire)
- **DPO consolidé** de plusieurs établissements (CL27-58) et **demandes éclatées** par établissement (§9.6, CL27-59) : vues et tables au niveau compte/plateforme, hors RLS d'établissement ; à concevoir avec le socle 28.
- **Anonymisation des comptes inactifs** (RGP-175, `cpt.compte_inactif`, passkeys supprimées) : touche `ent_user` et les passkeys, partagés entre établissements ; à confier au fil authentification.
- **Approbation côté éditeur** (« EDI + DIR », RGP-291) : ici, deux personnes de l'établissement ; la contre-signature de l'éditeur est un acte de plateforme.
- Aucun producteur n'implémente encore `SuppresseurEtablissement`. L'attestation est rendue en données ; son PDF vient du socle 7.

## Correctifs de revue
- La suppression exige **toujours** la remise des archives constatée et refuse tant qu'un gel (27 ou discipline) ou une réquisition reste ouvert.
