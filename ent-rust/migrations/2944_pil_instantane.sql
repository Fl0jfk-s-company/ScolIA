-- 2944 — Socle 47 (pilotage), lot PI3 : instantanés **figés** (mois arrêté, période close, constat, rapport, publication…) et leurs lignes
-- (`47_PILOTAGE.md` §27.4, R-PI18). Un instantané ne se modifie ni ne se supprime jamais (déclencheurs) : il est la copie, en lignes, de ce que
-- la porte unique rendait au moment du figement ; les cellules masquées n'y gardent aucune valeur. Non reconstructibles. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_instantane (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('mois_arrete', 'periode_close', 'constat', 'enquete', 'rapport', 'publication', 'annee_close', 'concordance')),
    periode_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    fige_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fige_par_user_id UUID,
    source_ref UUID,
    CONSTRAINT pil_instantane_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_instantane_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.pil_periode (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.pil_instantane_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    instantane_id UUID NOT NULL,
    indicateur_version_id UUID NOT NULL REFERENCES public.ref_pil_indicateur_version (id),
    modalite_1_id UUID,
    modalite_2_id UUID,
    numerateur NUMERIC(18,4),
    denominateur NUMERIC(18,4),
    effectif_base INTEGER CHECK (effectif_base IS NULL OR effectif_base >= 0),
    diffusion TEXT NOT NULL CHECK (diffusion IN ('publiable', 'masque_primaire', 'masque_secondaire', 'sans_objet', 'incomplet')),
    -- Une cellule masquée ne garde aucune valeur dans l'instantané.
    CONSTRAINT pil_instantane_valeur_masque_chk CHECK (diffusion = 'publiable' OR (numerateur IS NULL AND denominateur IS NULL AND effectif_base IS NULL)),
    CONSTRAINT pil_instantane_valeur_instantane_fk FOREIGN KEY (etablissement_id, instantane_id)
        REFERENCES public.pil_instantane (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT pil_instantane_valeur_modalite_1_fk FOREIGN KEY (etablissement_id, modalite_1_id)
        REFERENCES public.pil_modalite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT pil_instantane_valeur_modalite_2_fk FOREIGN KEY (etablissement_id, modalite_2_id)
        REFERENCES public.pil_modalite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS pil_instantane_valeur_idx ON public.pil_instantane_valeur (etablissement_id, instantane_id);

CREATE OR REPLACE FUNCTION public.ent_trg_pil_fige() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est figé (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS pil_instantane_fige ON public.pil_instantane;
CREATE TRIGGER pil_instantane_fige BEFORE UPDATE OR DELETE ON public.pil_instantane
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_fige();
DROP TRIGGER IF EXISTS pil_instantane_sans_truncate ON public.pil_instantane;
CREATE TRIGGER pil_instantane_sans_truncate BEFORE TRUNCATE ON public.pil_instantane
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_pil_fige();
DROP TRIGGER IF EXISTS pil_instantane_valeur_fige ON public.pil_instantane_valeur;
CREATE TRIGGER pil_instantane_valeur_fige BEFORE UPDATE OR DELETE ON public.pil_instantane_valeur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pil_fige();
DROP TRIGGER IF EXISTS pil_instantane_valeur_sans_truncate ON public.pil_instantane_valeur;
CREATE TRIGGER pil_instantane_valeur_sans_truncate BEFORE TRUNCATE ON public.pil_instantane_valeur
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_pil_fige();

SELECT ent_rls_poser(ARRAY['pil_instantane', 'pil_instantane_valeur']);
