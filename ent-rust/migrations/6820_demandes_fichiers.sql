-- 6462 — Fichiers joints à une demande ou à une réponse (socle N1, mise en service du module).
--
-- Même choix que les pièces d'absences de personnel (socle 15) : type contrôlé par signature binaire, octets dans
-- `ent-object` (objet immuable, empreinte), aucun nom de fichier conservé, lecture par lien pré-signé court après
-- contrôle du droit. `ent_dem_piece` (références au socle 7) reste inchangée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_dem_fichier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    message_id UUID,
    visibilite TEXT NOT NULL CHECK (visibilite IN ('demandeur', 'interne')),
    cle_objet TEXT NOT NULL,
    mime TEXT NOT NULL,
    taille BIGINT NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL,
    depose_par_personne_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_dem_fichier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_dem_fichier_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_dem_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_dem_fichier_message_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES public.ent_dem_message (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_dem_fichier_demande_idx ON public.ent_dem_fichier (etablissement_id, demande_id);
SELECT public.ent_rls_poser(ARRAY['ent_dem_fichier']);
