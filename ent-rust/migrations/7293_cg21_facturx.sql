-- 7293 — Socle 48, lot CG21 : Factur-X. Le XML incorporé à un PDF est lu sans OCR ; la lecture structurée est conservée à part du texte
-- du PDF (ajout seul) pour comparer les deux : un écart entre le XML et ce qui est imprimé est un contrôle `facturx_ecart`
-- (décision humaine, jamais de rejet ni de validation automatique). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_piece_structure (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (length(texte) BETWEEN 1 AND 60000),
    cree_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, piece_id),
    CONSTRAINT ent_cg_piece_structure_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES public.ent_cg_piece_entrante (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_piece_structure_ajout_seul ON public.ent_cg_piece_structure;
CREATE TRIGGER ent_cg_piece_structure_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_piece_structure
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();
SELECT ent_rls_poser(ARRAY['ent_cg_piece_structure']);

ALTER TABLE public.ent_cg_lecture_controle DROP CONSTRAINT IF EXISTS ent_cg_lecture_controle_code_check;
ALTER TABLE public.ent_cg_lecture_controle ADD CONSTRAINT ent_cg_lecture_controle_code_check CHECK (code IN (
    'total_incoherent', 'taux_tva_inhabituel', 'date_future', 'date_ancienne', 'echeance_avant_date', 'siren_invalide', 'iban_invalide',
    'doublon', 'iban_different', 'montant_inhabituel', 'fournisseur_inconnu', 'texte_suspect', 'facturx_ecart'));
