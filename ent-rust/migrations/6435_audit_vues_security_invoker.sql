-- Audit 2026-12-11, constat R1 : six vues créées avant la généralisation de `security_invoker` sont évaluées avec
-- les droits de leur propriétaire. Si le rôle de migration est superutilisateur ou BYPASSRLS, elles contournent la RLS
-- d'établissement même sous FORCE. `ALTER VIEW … SET (security_invoker = true)` est idempotent et ne change aucune colonne.
-- Posée en fin de tableau (règle 38), donc après les `CREATE OR REPLACE VIEW` de 121, 260, 265, 276 et 306.
ALTER VIEW IF EXISTS ent_dossier_orphelins_v           SET (security_invoker = true);
ALTER VIEW IF EXISTS ent_eleve_lien_actif              SET (security_invoker = true);
ALTER VIEW IF EXISTS ent_eleve_lien_communicant        SET (security_invoker = true);
ALTER VIEW IF EXISTS ent_eleve_lien_sollicitable       SET (security_invoker = true);
ALTER VIEW IF EXISTS ent_inscription_offre_occupation  SET (security_invoker = true);
ALTER VIEW IF EXISTS ent_personne_divergence_compte_v  SET (security_invoker = true);
