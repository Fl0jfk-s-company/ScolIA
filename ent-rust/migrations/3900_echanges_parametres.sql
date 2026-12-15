-- Socle 9 (interopérabilité), lot X1b — migration 3900 : paramétrage des échanges par établissement.
-- Réf. : docs/socles/09_INTEROP.md §15.1 (brique `echanges`, plage 3900–3908).
--
-- Contenu : profil de l'établissement (public, privé sous contrat, hors contrat, agricole) et ses degrés, connecteurs
-- activés, canaux de dépôt. Additive et rejouable. Aucune colonne semi-structurée, aucun tableau, aucun binaire (D-036) :
-- les `degres TEXT[]` et la `planification JSONB` de la conception deviennent une table de lignes, et la planification
-- vient avec le lot de surveillance (3907).
-- Aucun secret n'est stocké : `secret_ref` est une RÉFÉRENCE au coffre (jamais la valeur).

CREATE TABLE IF NOT EXISTS ent_ech_profil (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    profil TEXT NOT NULL CHECK (profil IN ('public', 'prive_contrat', 'hors_contrat', 'agricole_public', 'agricole_prive')),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID
);

CREATE TABLE IF NOT EXISTS ent_ech_profil_degre (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    degre TEXT NOT NULL CHECK (degre IN ('premier', 'college', 'lycee')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, degre),
    CONSTRAINT ent_ech_profil_degre_profil_fk FOREIGN KEY (etablissement_id)
        REFERENCES ent_ech_profil (etablissement_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_ech_connecteur_etab (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Code du catalogue du crate `ent-echanges` (`tableur.eleves`, `siecle.bee.eleves`…).
    connecteur TEXT NOT NULL CHECK (connecteur ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$' AND length(connecteur) <= 80),
    actif BOOLEAN NOT NULL DEFAULT false,
    version_preferee TEXT CHECK (version_preferee IS NULL OR length(version_preferee) BETWEEN 1 AND 40),
    active_le TIMESTAMPTZ,
    active_par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ech_connecteur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ech_connecteur_etab_uq UNIQUE (etablissement_id, connecteur),
    -- Un connecteur actif dit qui l'a activé et quand.
    CONSTRAINT ent_ech_connecteur_etab_actif_chk CHECK (NOT actif OR (active_le IS NOT NULL AND active_par_user_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS ent_ech_canal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    connecteur TEXT NOT NULL CHECK (connecteur ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$' AND length(connecteur) <= 80),
    nature TEXT NOT NULL CHECK (nature IN ('sftp', 'webservice', 'reception_centrale')),
    hote TEXT CHECK (hote IS NULL OR length(hote) BETWEEN 1 AND 253),
    identifiant TEXT CHECK (identifiant IS NULL OR length(identifiant) BETWEEN 1 AND 120),
    -- Référence au coffre de secrets (jamais la valeur).
    secret_ref TEXT CHECK (secret_ref IS NULL OR length(secret_ref) BETWEEN 1 AND 200),
    dernier_test_le TIMESTAMPTZ,
    dernier_test_ok BOOLEAN,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ech_canal_uq UNIQUE (etablissement_id, connecteur, nature),
    CONSTRAINT ent_ech_canal_test_chk CHECK ((dernier_test_le IS NULL) = (dernier_test_ok IS NULL))
);

SELECT ent_rls_poser(ARRAY[
    'ent_ech_profil',
    'ent_ech_profil_degre',
    'ent_ech_connecteur_etab',
    'ent_ech_canal'
]);
