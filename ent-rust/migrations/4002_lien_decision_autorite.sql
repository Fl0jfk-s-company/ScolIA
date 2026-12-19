-- 4002 — Socle 4, lot A4a : qualité juridique d'un lien et décisions sur l'autorité (`04_ADMINISTRATIF.md` §8.6, ADM-32, ADM-35).
--   * `ent_eleve_lien.qualite` : qualité reconnue par le droit. NULL = non qualifiée : la lecture la déduit de `autorite_parentale`
--     (titulaire_conjoint ou sans_autorite), aucun lien existant ne change. `autorite_parentale` reste la projection lue partout.
--   * `ent_eleve_lien_decision` : journal des décisions, AJOUT SEUL (aucune modification ni suppression). Le motif est scellé
--     (AES-256-GCM, `champs_chiffres`) ; la référence de pièce (n° de jugement) est une référence, jamais une copie.
-- Additive et rejouable. Aucune colonne JSON (D-036).
ALTER TABLE public.ent_eleve_lien ADD COLUMN IF NOT EXISTS qualite TEXT;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_eleve_lien_qualite_chk') THEN
        ALTER TABLE public.ent_eleve_lien ADD CONSTRAINT ent_eleve_lien_qualite_chk CHECK (qualite IS NULL OR qualite IN
            ('titulaire_conjoint', 'titulaire_exclusif', 'sans_autorite', 'autorite_retiree', 'tuteur', 'delegataire',
             'service_gardien', 'tiers_digne_confiance', 'representant_majeur', 'aucune'));
    END IF;
END $$;

-- Copie typée des liens supprimés par une fusion de personnes : même colonne (garde de dérive tests_d036).
ALTER TABLE public.ent_personne_fusion_lien_supprime ADD COLUMN IF NOT EXISTS qualite TEXT;

CREATE TABLE IF NOT EXISTS public.ent_eleve_lien_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lien_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('decision', 'correction', 'fin')),
    qualite_avant TEXT NOT NULL,
    qualite_apres TEXT NOT NULL,
    autorite_avant BOOLEAN NOT NULL,
    autorite_apres BOOLEAN NOT NULL,
    effet_du DATE NOT NULL,
    reference_piece TEXT CHECK (reference_piece IS NULL OR length(btrim(reference_piece)) BETWEEN 1 AND 120),
    motif_scelle TEXT,
    enregistre_par UUID NOT NULL,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_eleve_lien_decision_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES public.ent_eleve_lien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_eleve_lien_decision_qualites_chk CHECK (
        qualite_avant IN ('titulaire_conjoint', 'titulaire_exclusif', 'sans_autorite', 'autorite_retiree', 'tuteur', 'delegataire',
                          'service_gardien', 'tiers_digne_confiance', 'representant_majeur', 'aucune')
        AND qualite_apres IN ('titulaire_conjoint', 'titulaire_exclusif', 'sans_autorite', 'autorite_retiree', 'tuteur', 'delegataire',
                          'service_gardien', 'tiers_digne_confiance', 'representant_majeur', 'aucune'))
);
CREATE INDEX IF NOT EXISTS ent_eleve_lien_decision_lien_idx ON public.ent_eleve_lien_decision (etablissement_id, lien_id, enregistre_le);
CREATE INDEX IF NOT EXISTS ent_eleve_lien_decision_eleve_idx ON public.ent_eleve_lien_decision (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.ent_trg_lien_decision_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'ent_eleve_lien_decision est en ajout seul'
        USING ERRCODE = 'integrity_constraint_violation';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_eleve_lien_decision_ajout_seul ON public.ent_eleve_lien_decision;
CREATE TRIGGER ent_eleve_lien_decision_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_eleve_lien_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_lien_decision_ajout_seul();

DROP TRIGGER IF EXISTS ent_eleve_lien_decision_truncate ON public.ent_eleve_lien_decision;
CREATE TRIGGER ent_eleve_lien_decision_truncate BEFORE TRUNCATE ON public.ent_eleve_lien_decision
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_lien_decision_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_eleve_lien_decision']);
