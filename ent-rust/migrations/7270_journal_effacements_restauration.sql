-- 7270 — Socle 27, R-RG22 : après la restauration d'une sauvegarde, ce qui avait été effacé ne revient pas. Additive et rejouable.
--
-- Le journal des effacements est écrit HORS de la base, dans le stockage d'objets (`conservation_rejeu`). La base ne garde que ce
-- qu'elle en a déjà appliqué : une base restaurée est donc en retard sur le journal, et cela se voit. Identifiants seulement.

-- Où en est la base. `portee` : un établissement, ou l'UUID nul pour toute la base.
CREATE TABLE IF NOT EXISTS cons_rejeu_etat (
    portee       UUID PRIMARY KEY,
    -- Dernière copie du registre de l'établissement que cette base a écrite ou rejouée.
    copie        BIGINT NOT NULL DEFAULT 0 CHECK (copie >= 0),
    -- Vrai : des effacements restent à refaire, l'ENT reste fermé.
    attendu      BOOLEAN NOT NULL DEFAULT false,
    -- Rejeu commencé puis interrompu : il repart de cet instant.
    rejeu_depuis TIMESTAMPTZ,
    -- Ligne de toute la base : préfixe du journal des comptes et des établissements, propre à cette base et à ses sauvegardes.
    lignee       UUID,
    maj_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_rejeu_etat_lignee CHECK (
        (lignee IS NOT NULL) = (portee = '00000000-0000-0000-0000-000000000000'::uuid))
);
INSERT INTO cons_rejeu_etat (portee, lignee)
VALUES ('00000000-0000-0000-0000-000000000000', gen_random_uuid())
ON CONFLICT (portee) DO NOTHING;

-- Comptes anonymisés et établissements supprimés : la ligne naît dans la transaction qui efface.
CREATE TABLE IF NOT EXISTS cons_journal_effacement (
    numero   BIGINT PRIMARY KEY CHECK (numero >= 1),
    nature   TEXT NOT NULL CHECK (nature IN ('compte', 'etablissement')),
    objet_id UUID NOT NULL,
    fait_le  TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Effacements accordés refaits après une restauration : la demande qui les portait peut manquer à la base restaurée.
CREATE TABLE IF NOT EXISTS cons_effacement_rejoue (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    effacement_id    UUID NOT NULL,
    rejoue_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, effacement_id)
);
SELECT ent_rls_poser(ARRAY['cons_effacement_rejoue']);
