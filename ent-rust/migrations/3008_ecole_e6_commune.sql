-- 3008 — Socle 50 (premier degré), lot E50-6 : relation avec la commune (convention, journal des listes remises).
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §2 (principe 6) et §3 (E50-6). Additive et rejouable. Règle 38 : fin de
-- tableau ; RLS par `ent_rls_poser` ; fonctions avec `SET search_path` ; aucun JSON (D-036).
-- La commune ne reçoit que ce que la convention de l'école autorise : nom, prénom, classe et niveaux toujours ;
-- date de naissance et régime de restauration seulement si la convention les prévoit. Jamais d'allergie, d'absence
-- ni de texte libre.

CREATE TABLE IF NOT EXISTS public.ent_ecole_commune_convention (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    site_id           UUID NOT NULL,
    libelle           TEXT NOT NULL,
    avec_naissance    BOOLEAN NOT NULL DEFAULT false,
    avec_regime       BOOLEAN NOT NULL DEFAULT false,
    actif             BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_convention_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_ecole_convention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_convention_site_uq UNIQUE (etablissement_id, site_id),
    CONSTRAINT ent_ecole_convention_site_fk FOREIGN KEY (etablissement_id, site_id)
        REFERENCES public.ent_site (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal des listes remises : ni fichier ni identité, en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_ecole_commune_liste (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    convention_id     UUID NOT NULL,
    au                DATE NOT NULL,
    nb_lignes         INTEGER NOT NULL,
    avec_naissance    BOOLEAN NOT NULL,
    avec_regime       BOOLEAN NOT NULL,
    par_user_id       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_commune_liste_nb_chk CHECK (nb_lignes >= 0),
    CONSTRAINT ent_ecole_commune_liste_convention_fk FOREIGN KEY (etablissement_id, convention_id)
        REFERENCES public.ent_ecole_commune_convention (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_ecole_commune_liste_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal des listes communales : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_commune_liste_seul ON public.ent_ecole_commune_liste;
CREATE TRIGGER ent_ecole_commune_liste_seul BEFORE UPDATE OR DELETE ON public.ent_ecole_commune_liste
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_commune_liste_seul();
DROP TRIGGER IF EXISTS ent_ecole_commune_liste_sans_truncate ON public.ent_ecole_commune_liste;
CREATE TRIGGER ent_ecole_commune_liste_sans_truncate BEFORE TRUNCATE ON public.ent_ecole_commune_liste
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ecole_commune_liste_seul();

SELECT ent_rls_poser(ARRAY['ent_ecole_commune_convention', 'ent_ecole_commune_liste']);
