-- 7535 — Socle 46, lot DEM10 : urne électronique. CODÉE MAIS DÉSACTIVÉE : aucune route, aucun écran, constante
-- `VOTE_ELECTRONIQUE_ACTIF = false` (elections_urne.rs) et `ent_election_electronique_chk` interdisent son usage.
-- L'activation demande l'expertise indépendante de l'arrêté du 2 juillet 2024 et la décision de l'établissement.
-- Clé et bulletins en hexadécimal : aucun contenu binaire en base (E5).
-- Aucune colonne ne relie un bulletin à un électeur ; les bulletins ne portent ni date ni ordre.

CREATE TABLE IF NOT EXISTS public.ent_urne (
    election_id       UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    cle_publique      TEXT NOT NULL CHECK (cle_publique ~ '^[0-9a-f]{64}$'),
    seuil             SMALLINT NOT NULL CHECK (seuil >= 2),
    parts             SMALLINT NOT NULL CHECK (parts <= 15),
    empreintes_parts  TEXT[] NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'scellee' CHECK (etat IN ('scellee', 'close', 'depouillee')),
    empreinte_close   TEXT,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_urne_seuil_chk CHECK (parts >= seuil),
    CONSTRAINT ent_urne_close_chk CHECK ((etat = 'scellee') = (empreinte_close IS NULL)),
    CONSTRAINT ent_urne_etab_uq UNIQUE (etablissement_id, election_id),
    CONSTRAINT ent_urne_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT
);

-- Secret de vote à usage unique, remis à l'électeur par un autre canal : seule son empreinte est gardée.
CREATE TABLE IF NOT EXISTS public.ent_urne_jeton (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    election_id       UUID NOT NULL,
    electeur_id       UUID NOT NULL,
    empreinte         TEXT NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_urne_jeton_uq UNIQUE (etablissement_id, election_id, electeur_id),
    CONSTRAINT ent_urne_jeton_urne_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_urne (etablissement_id, election_id) ON DELETE CASCADE,
    CONSTRAINT ent_urne_jeton_electeur_fk FOREIGN KEY (etablissement_id, electeur_id)
        REFERENCES public.ent_election_electeur (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_urne_bulletin (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    election_id       UUID NOT NULL,
    chiffre           TEXT NOT NULL CHECK (length(chiffre) BETWEEN 96 AND 8192 AND chiffre ~ '^([0-9a-f]{2})+$'),
    empreinte         TEXT NOT NULL,
    CONSTRAINT ent_urne_bulletin_uq UNIQUE (etablissement_id, election_id, empreinte),
    CONSTRAINT ent_urne_bulletin_urne_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_urne (etablissement_id, election_id) ON DELETE RESTRICT
);

-- Bulletins intangibles : ni modification ni suppression. Seule exception, la purge volontaire d'un établissement
-- entier (`SET LOCAL ent.purge_etablissement = 'on'`, jamais posé par l'application).
CREATE OR REPLACE FUNCTION public.ent_urne_bulletin_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.purge_etablissement', true) = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'urne : un bulletin déposé ne se modifie ni ne se supprime' USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS ent_urne_bulletin_garde ON public.ent_urne_bulletin;
CREATE TRIGGER ent_urne_bulletin_garde BEFORE UPDATE OR DELETE ON public.ent_urne_bulletin
    FOR EACH ROW EXECUTE FUNCTION public.ent_urne_bulletin_garde();

ALTER TABLE public.ent_election_emargement DROP CONSTRAINT IF EXISTS ent_election_emargement_modalite_check;
ALTER TABLE public.ent_election_emargement DROP CONSTRAINT IF EXISTS ent_election_emargement_modalite_chk;
ALTER TABLE public.ent_election_emargement ADD CONSTRAINT ent_election_emargement_modalite_chk
    CHECK (modalite IN ('urne', 'correspondance', 'electronique'));

SELECT ent_rls_poser(ARRAY['ent_urne', 'ent_urne_jeton', 'ent_urne_bulletin']);
