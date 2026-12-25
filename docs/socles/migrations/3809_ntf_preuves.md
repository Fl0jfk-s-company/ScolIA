
### Socle 8, lot N8 (2026-12-13)
**3809** `ntf_preuves` (socle 8, lot N8 : `ent_ntf_trace` en ajout seul — ouvert, lu, accusé, prise de connaissance par lien, escalade, correction — sans clé étrangère vers le destinataire pour ne pas bloquer sa purge (lot N13) ; `ent_ntf_correction`, une correction par avis remis (CN-02) ; vue publiée `ent_ntf_etat_v` en `security_invoker`, sans contenu ni coordonnée ; RLS posée dans la migration). Compte RLS de `tests_rls.rs` : +2. Sa fonction `ent_trg_ntf_trace_ajout_seul` porte son `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
