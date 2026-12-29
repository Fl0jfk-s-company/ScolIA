-- 7935 — Constat d'effectifs figé, par commune de résidence et par niveau, à une date (justification des forfaits
-- versés par les collectivités : forfait communal, forfait d'externat). Les lignes ne portent que l'identifiant de
-- l'élève, sa commune et son niveau : ni nom ni adresse. Constat et lignes en ajout seul. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_eff_constat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    arrete_au DATE NOT NULL,
    fige_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fige_par UUID NOT NULL,
    CONSTRAINT ent_eff_constat_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_eff_ligne (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    constat_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    -- 'commune' : comptée ; 'alternance' : deux communes, à répartir ; 'sans_commune' ; 'a_part' : adresse protégée ou
    -- dossier confidentiel (ni commune ni nom sur les états).
    situation TEXT NOT NULL CHECK (situation IN ('commune', 'alternance', 'sans_commune', 'a_part')),
    commune_cog TEXT,
    commune TEXT,
    niveau TEXT NOT NULL,
    niveau_ordre SMALLINT NOT NULL DEFAULT 0,
    PRIMARY KEY (etablissement_id, constat_id, eleve_id),
    CONSTRAINT ent_eff_ligne_commune_chk CHECK ((situation = 'commune') = (commune_cog IS NOT NULL)),
    CONSTRAINT ent_eff_ligne_constat_fk FOREIGN KEY (etablissement_id, constat_id)
        REFERENCES public.ent_eff_constat (etablissement_id, id)
);

CREATE OR REPLACE FUNCTION public.ent_eff_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'constat d''effectifs figé : ajout seul' USING ERRCODE = '23514';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_eff_constat_ajout_seul ON public.ent_eff_constat;
CREATE TRIGGER ent_eff_constat_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_eff_constat
    FOR EACH ROW EXECUTE FUNCTION public.ent_eff_ajout_seul();
DROP TRIGGER IF EXISTS ent_eff_ligne_ajout_seul ON public.ent_eff_ligne;
CREATE TRIGGER ent_eff_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_eff_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_eff_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_eff_constat', 'ent_eff_ligne']);
