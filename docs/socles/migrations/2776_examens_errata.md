# Migration 2776 — Socle 38 examens : errata (EXA-422)

Plage : réserve 2776 du socle 38. Additive et rejouable (`CREATE … IF NOT EXISTS`, `OR REPLACE`), RLS posée par `ent_rls_poser`.

| Table | Rôle | Particularités |
|---|---|---|
| `ent_exa_erratum` | une correction du sujet communiquée en cours d'épreuve (« question 3 : lire 12 et non 21 ») | numéro 1 à 99 par épreuve, texte de 1 à 600 caractères, ajout seul (trigger), écrit seulement sur une épreuve `prevue` |
| `ent_exa_erratum_lu` | accusé de lecture d'une personne affectée à une salle de l'épreuve | une seule fois par personne et par erratum, ajout seul |

- Aucune donnée de candidat ; aucune colonne JSON. Une erreur d'erratum se corrige par un nouvel erratum (jamais de modification).
- Registre des données (`registre_donnees.rs`) : `ent_exa_erratum` (établissement) ; `ent_exa_erratum_lu` (donnée personnelle, hors export).
- Événement publié : `examens.erratum` (aggregate = l'épreuve), à chaque publication.
- Exception D-036 : aucune.
