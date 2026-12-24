# 6468 et 6469 — accès après la sortie, effacements validés (socle 27, G12)

- **6468** `sortie_eleve_acces` : tables `cons_reglage_sortie` et `eleve_acces_famille_ferme` (RLS) ; colonnes de `cons_sortie`, `cons_echeance.eleve_id` (repris pour l'existant), `eleve_compte_suspendu.adhesion_fermee` ; vues `ent_eleve_lien_famille` et `ent_eleve_lien_rubrique`, fonction `ent_san_famille_autorisee` redéfinies avec la fermeture ; `ent_diffusion_essentielle`, `ent_diffusion_coupee` et leurs déclencheurs.
- **6469** `effacements_valides` : préparation, validation et annulation sur `cons_effacement` ; verrou `cons_verrou_destruction` partagé par les gels, réquisitions et demandes ; `cons_effacement_blocage` ; gardes des photos et des coordonnées, qui acceptent la suppression dans la seule transaction d'un effacement validé.

Rejouables. Aucune donnée supprimée par la migration. Une migration ultérieure qui redéfinit l'une de ces vues ou gardes doit garder la clause de fermeture ou d'effacement. Détail : `docs/socles/27_G12_LIVRAISON.md`.
