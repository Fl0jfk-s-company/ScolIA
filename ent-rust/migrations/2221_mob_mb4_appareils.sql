-- Socle 11, lot MB4b (plage 2220–2239) : appareils liés à un compte (clé publique d'appareil).
-- Réf. : docs/socles/11_APPLICATIONS_MOBILES.md §5.2, §8 (MEN-02, MEN-03, MEN-10), §9 (MB4) ; `mobile_signature.rs` (MB4a).
-- Aucune fonction créée ici (règle 38 : rien à fixer côté `search_path`) ; aucune colonne JSON ni binaire (D-036) :
-- la clé publique est le point P-256 non compressé (65 octets) en base64url sans remplissage (87 caractères).
--
-- Une ligne = un appareil enrôlé par une personne, avec la session qui l'a enrôlé. Jamais effacée à la révocation :
-- la ligne reste (motif et date) comme trace de l'inscription et de la révocation. La clé privée ne quitte jamais
-- l'appareil ; le serveur ne garde que la clé publique, qui ne sert qu'à vérifier des signatures.

CREATE TABLE IF NOT EXISTS ent_mob_appareil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    -- Session qui a enrôlé l'appareil. Supprimée, elle laisse l'appareil en place (SET NULL) ; révoquée, elle ne
    -- rend pas l'appareil inutilisable à elle seule : c'est l'objet de la révocation de l'appareil.
    session_id UUID REFERENCES ent_session (id) ON DELETE SET NULL,
    nom TEXT NOT NULL CHECK (char_length(nom) BETWEEN 1 AND 80),
    plateforme TEXT NOT NULL CHECK (plateforme IN ('android', 'ios')),
    cle_publique TEXT NOT NULL CHECK (cle_publique ~ '^[A-Za-z0-9_-]{87}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    derniere_vue_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le TIMESTAMPTZ,
    revoque_motif TEXT CHECK (revoque_motif IN
        ('personne', 'perdu', 'direction', 'remplace', 'session_revoquee', 'acces_ferme', 'restauration')),
    CONSTRAINT ent_mob_appareil_revocation_chk CHECK ((revoque_le IS NULL) = (revoque_motif IS NULL))
);

-- Une clé publique active n'appartient qu'à un appareil par établissement : une clé matérielle n'a qu'un titulaire.
CREATE UNIQUE INDEX IF NOT EXISTS ent_mob_appareil_cle_active_uq
    ON ent_mob_appareil (etablissement_id, cle_publique) WHERE revoque_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_mob_appareil_personne_idx
    ON ent_mob_appareil (etablissement_id, user_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_mob_appareil_session_idx
    ON ent_mob_appareil (session_id) WHERE session_id IS NOT NULL AND revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_mob_appareil']);
