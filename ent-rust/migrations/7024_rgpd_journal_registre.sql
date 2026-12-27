-- 7024 — Socle 27 : journal du registre des traitements et du statut de l'établissement (contre-revue du 26 décembre).
-- Une ligne par information changée : qui, quand, l'ancien texte et le nouveau. Ajout seul. Additive et rejouable.
CREATE TABLE IF NOT EXISTS rgp_registre_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evenement TEXT NOT NULL CHECK (evenement IN (
        'fiche_modifiee', 'proposition_retenue', 'traitement_ajoute', 'traitement_retire', 'destinataire_ajoute',
        'destinataire_retire', 'soustraitant_ajoute', 'soustraitant_retire', 'statut_modifie')),
    -- Traitement, sous-traitant ou établissement concerné, tel qu'il s'appelait alors.
    objet TEXT NOT NULL CHECK (length(objet) BETWEEN 1 AND 600),
    champ TEXT CHECK (champ IS NULL OR champ IN (
        'finalite', 'base_legale', 'base_legale_motif', 'responsable', 'responsable_libelle', 'destinataire', 'statut')),
    ancienne_valeur TEXT CHECK (ancienne_valeur IS NULL OR length(ancienne_valeur) <= 4000),
    nouvelle_valeur TEXT CHECK (nouvelle_valeur IS NULL OR length(nouvelle_valeur) <= 4000),
    par_compte_id UUID,
    par_role TEXT CHECK (par_role IS NULL OR length(par_role) <= 60),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS rgp_registre_journal_etab_idx ON rgp_registre_journal (etablissement_id, le DESC);

CREATE OR REPLACE FUNCTION rgp_registre_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'rgp_registre_journal est en ajout seul (% interdit)', TG_OP USING ERRCODE = '42501';
END;
$$;
CREATE OR REPLACE TRIGGER rgp_registre_journal_ajout_seul_trg
    BEFORE UPDATE OR DELETE ON rgp_registre_journal
    FOR EACH ROW EXECUTE FUNCTION rgp_registre_journal_ajout_seul();
CREATE OR REPLACE TRIGGER rgp_registre_journal_sans_truncate_trg
    BEFORE TRUNCATE ON rgp_registre_journal
    FOR EACH STATEMENT EXECUTE FUNCTION rgp_registre_journal_ajout_seul();

-- Le visa d'archives d'une règle déjà validée suit le statut de l'établissement : ce changement laisse une trace.
ALTER TABLE cons_regle_journal DROP CONSTRAINT IF EXISTS cons_regle_journal_evenement_check;
ALTER TABLE cons_regle_journal ADD CONSTRAINT cons_regle_journal_evenement_check CHECK (evenement IN (
    'proposee', 'ajustee', 'validee', 'remplacee', 'dpo_designe', 'dpo_retire', 'visa_exige'));

SELECT ent_rls_poser(ARRAY['rgp_registre_journal']);
