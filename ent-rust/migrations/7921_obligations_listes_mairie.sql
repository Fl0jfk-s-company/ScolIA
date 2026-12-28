-- 7921 — Listes des élèves aux mairies (code de l'éducation, art. L131-6 et R131-3 : déclaration des enfants soumis à
-- l'obligation scolaire dans les huit jours de la rentrée, puis état des mutations à la fin de chaque mois).
-- L'ENT produit la liste par commune de résidence ; l'envoi reste humain : cette table garde la trace (quoi, quand, qui,
-- combien), jamais les noms. Ajout seul. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_mairie_envoi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('rentree', 'mutations')),
    -- Liste de rentrée : date d'arrêt ; mutations : premier jour du mois.
    periode DATE NOT NULL,
    commune_cog TEXT NOT NULL CHECK (commune_cog ~ '^[0-9AB]{5}$'),
    nb_enfants INTEGER NOT NULL CHECK (nb_enfants BETWEEN 0 AND 100000),
    envoye_le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_mairie_envoi_idx ON public.ent_mairie_envoi (etablissement_id, nature, periode);

CREATE OR REPLACE FUNCTION public.ent_mairie_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'envois aux mairies : écriture en ajout seul' USING ERRCODE = '23514';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_mairie_envoi_ajout_seul ON public.ent_mairie_envoi;
CREATE TRIGGER ent_mairie_envoi_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_mairie_envoi
    FOR EACH ROW EXECUTE FUNCTION public.ent_mairie_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_mairie_envoi']);
