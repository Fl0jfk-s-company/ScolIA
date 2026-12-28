-- 7933 — Registre public d'accessibilité d'un établissement recevant du public (code de la construction et de
-- l'habitation, art. R164-6 ; arrêté du 19 avril 2017). Un registre par site ; chaque rubrique est saisie en ajout seul
-- (la dernière fait foi), ce qui garde l'historique de ce qui était affiché. Aucune donnée de personne accueillie.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_acc_registre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    site TEXT NOT NULL CHECK (char_length(btrim(site)) BETWEEN 1 AND 120),
    categorie SMALLINT NOT NULL CHECK (categorie BETWEEN 1 AND 5),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_acc_registre_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_acc_rubrique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    registre_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (char_length(code) BETWEEN 1 AND 40),
    statut TEXT NOT NULL CHECK (statut IN ('fourni', 'sans_objet', 'a_completer')),
    texte TEXT NOT NULL DEFAULT '' CHECK (char_length(texte) <= 2000),
    date_piece DATE,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_acc_rubrique_registre_fk FOREIGN KEY (etablissement_id, registre_id)
        REFERENCES public.ent_acc_registre (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_acc_rubrique_idx
    ON public.ent_acc_rubrique (etablissement_id, registre_id, code, saisi_le DESC);

CREATE OR REPLACE FUNCTION public.ent_acc_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'registre public d''accessibilité : écriture en ajout seul' USING ERRCODE = '23514';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_acc_rubrique_ajout_seul ON public.ent_acc_rubrique;
CREATE TRIGGER ent_acc_rubrique_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_acc_rubrique
    FOR EACH ROW EXECUTE FUNCTION public.ent_acc_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_acc_registre', 'ent_acc_rubrique']);
