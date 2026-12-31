-- Socle 8, lot N9 : diffusion à un niveau ou à un groupe, et correctif adressé aux seules personnes qui ont reçu le
-- message. Seules les contraintes changent (rejouable) ; la programmation à une date réutilise `annulable_jusqua`.
ALTER TABLE ent_ntf_diffusion DROP CONSTRAINT IF EXISTS ent_ntf_diffusion_audience_type_check;
ALTER TABLE ent_ntf_diffusion ADD CONSTRAINT ent_ntf_diffusion_audience_type_check
    CHECK (audience_type IN ('etablissement', 'classe', 'niveau', 'groupe', 'non_lecteurs', 'correctif'));
ALTER TABLE ent_ntf_diffusion DROP CONSTRAINT IF EXISTS ent_ntf_diffusion_ref_chk;
ALTER TABLE ent_ntf_diffusion ADD CONSTRAINT ent_ntf_diffusion_ref_chk
    CHECK (audience_type IN ('non_lecteurs', 'correctif')
           OR (audience_type IN ('classe', 'niveau', 'groupe')) = (audience_ref IS NOT NULL));
ALTER TABLE ent_ntf_diffusion DROP CONSTRAINT IF EXISTS ent_ntf_diffusion_relance_chk;
ALTER TABLE ent_ntf_diffusion ADD CONSTRAINT ent_ntf_diffusion_relance_chk
    CHECK ((audience_type IN ('non_lecteurs', 'correctif')) = (relance_de IS NOT NULL));
