-- 2554 — Socle 27, palier G11 : branchement producteur de la sortie d'un élève (RGP-171 à RGP-174).
-- Suspension réversible du compte face élève (socle 2) : le lien ent_eleve_compte est mis de côté, pas détruit,
-- pour que la réintégration puisse le rétablir. Coupure des diffusions futures (socles 8, 16, 17) : un drapeau
-- daté que les producteurs de diffusion consultent. Aucun JSON ni tableau.

CREATE TABLE IF NOT EXISTS eleve_compte_suspendu (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES ent_user (id),
    suspendu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id)
);

CREATE TABLE IF NOT EXISTS eleve_diffusion_coupee (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    coupee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id)
);

SELECT ent_rls_poser(ARRAY['eleve_compte_suspendu', 'eleve_diffusion_coupee']);
