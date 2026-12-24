-- 458 — Socle 10 (emploi du temps), lot T9 : abonnements iCal à jeton (docs/socles/10_EMPLOI_DU_TEMPS.md §13.4, EDT-116, D14).
--
-- Un agenda externe (Apple, Google, Outlook) n'envoie ni cookie ni jeton d'API : l'adresse d'abonnement porte un jeton aléatoire
-- (244 bits), dont SEULE l'empreinte SHA-256 est gardée ; le jeton en clair n'est montré qu'une fois. L'abonnement est
-- révocable et expire ; les droits du compte abonné sont relus à chaque lecture du flux. Une ligne n'est jamais supprimée.
-- Additive, rejouable (E8). Aucune colonne JSON ni tableau (D-036). RLS posée dans le même fichier.

CREATE TABLE IF NOT EXISTS ent_edt_abonnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id),
    -- `moi` : l'emploi du temps du personnel abonné ; `eleve` : celui d'un élève (l'élève lui-même ou un responsable).
    cible TEXT NOT NULL CHECK (cible IN ('moi', 'eleve')),
    eleve_id UUID,
    jeton_hash CHAR(64) NOT NULL CHECK (jeton_hash ~ '^[0-9a-f]{64}$'),
    expire_le TIMESTAMPTZ NOT NULL,
    revoque_le TIMESTAMPTZ,
    dernier_acces_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_abonnement_jeton_uq UNIQUE (jeton_hash),
    CONSTRAINT ent_edt_abonnement_cible_chk CHECK ((cible = 'eleve') = (eleve_id IS NOT NULL)),
    CONSTRAINT ent_edt_abonnement_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_edt_abonnement_user_idx ON ent_edt_abonnement (etablissement_id, user_id) WHERE revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_edt_abonnement']);
