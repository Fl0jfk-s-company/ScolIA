-- Socle 17, lot AN12 : écran d'affichage du hall. Appareil déclaré, jeton haché et révocable, aucune session ;
-- seules les publications explicitement marquées (et toujours éligibles à la lecture) sont rendues.

CREATE TABLE IF NOT EXISTS public.ent_pub_ecran (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    libelle          TEXT NOT NULL,
    emplacement      TEXT NOT NULL,
    jeton_hash       TEXT NOT NULL,
    heure_debut      TIME NOT NULL DEFAULT '07:00',
    heure_fin        TIME NOT NULL DEFAULT '19:00',
    cree_par         UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le       TIMESTAMPTZ,
    revoque_par      UUID REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_ecran_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80),
    CONSTRAINT ent_pub_ecran_emplacement_chk CHECK (char_length(btrim(emplacement)) BETWEEN 1 AND 120),
    CONSTRAINT ent_pub_ecran_jeton_chk CHECK (jeton_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_pub_ecran_heures_chk CHECK (heure_debut < heure_fin),
    CONSTRAINT ent_pub_ecran_jeton_uq UNIQUE (etablissement_id, jeton_hash)
);

-- Marque « affichage écran » : liée à une version (une correction la fait tomber jusqu'à nouvelle confirmation).
CREATE TABLE IF NOT EXISTS public.ent_pub_ecran_publication (
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    version_numero   INTEGER NOT NULL,
    marquee_par      UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, publication_id),
    CONSTRAINT ent_pub_ecran_publication_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_pub_ecran', 'ent_pub_ecran_publication']);
