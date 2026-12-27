-- 7044 — Traduction des messages aux familles (I-015). Additive et rejouable.
-- La traduction n'est qu'une aide à la lecture : le message d'origine (`ent_msg.corps`) n'est jamais modifié.
CREATE TABLE IF NOT EXISTS ent_msg_traduction (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    message_version INTEGER NOT NULL CHECK (message_version >= 1),
    langue TEXT NOT NULL CHECK (langue IN ('fr', 'en', 'ar', 'es', 'pt', 'tr', 'ro', 'uk', 'ru', 'zh')),
    etat TEXT NOT NULL CHECK (etat IN ('en_cours', 'traduite', 'inutile', 'refusee', 'echec')),
    texte TEXT,
    motif TEXT CHECK (motif IS NULL OR motif IN ('sensible', 'trop_long', 'lien', 'sortie', 'indisponible')),
    fournisseur_code TEXT,
    modele_code TEXT,
    signalee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, message_id, message_version, langue),
    CONSTRAINT ent_msg_traduction_texte_chk CHECK ((etat = 'traduite') = (texte IS NOT NULL)),
    CONSTRAINT ent_msg_traduction_message_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_msg_traduction_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    actif BOOLEAN NOT NULL DEFAULT false,
    automatique BOOLEAN NOT NULL DEFAULT true,
    non_latin BOOLEAN NOT NULL DEFAULT false,
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Un message retiré, corrigé ou effacé emporte ses traductions, quel que soit le chemin d'écriture.
CREATE OR REPLACE FUNCTION ent_msg_traduction_oublier() RETURNS trigger AS $$
BEGIN
    DELETE FROM public.ent_msg_traduction
     WHERE etablissement_id = OLD.etablissement_id AND message_id = OLD.id;
    RETURN NULL;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_msg_traduction_oublier_trg ON ent_msg;
CREATE TRIGGER ent_msg_traduction_oublier_trg AFTER UPDATE OF corps, retire_le ON ent_msg
    FOR EACH ROW WHEN (OLD.corps IS DISTINCT FROM NEW.corps OR OLD.retire_le IS DISTINCT FROM NEW.retire_le)
    EXECUTE FUNCTION ent_msg_traduction_oublier();

SELECT ent_rls_poser(ARRAY['ent_msg_traduction', 'ent_msg_traduction_reglage']);
