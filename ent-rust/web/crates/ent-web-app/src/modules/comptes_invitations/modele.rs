//! Logique pure de l'écran d'invitation en lot : filtres, sélection, paquets d'envoi, bilan.

use std::collections::BTreeSet;

use ent_types::comptes_invitations::{
    CompteEnAttenteDto, EnvoiInvitationsDto, GenreEnAttente, ResultatInvitationDto,
};
use uuid::Uuid;

/// Taille d'un envoi (plafond du serveur).
pub const PAQUET: usize = 50;
/// Taille d'un lot d'agents (plafond du serveur).
pub const PAQUET_AGENTS: usize = 200;

pub fn libelle_profil(code: &str) -> &'static str {
    match code {
        "parent" => "Responsable",
        "eleve" => "Élève",
        "prof" => "Enseignant",
        "cpe" => "Vie scolaire",
        "administratif" => "Administratif",
        "direction" => "Direction",
        "admin" => "Administration",
        "accueil" => "Accueil",
        "infirmerie" => "Infirmerie",
        "psy" => "Psychologue",
        "compta" => "Comptabilité",
        _ => "Personnel",
    }
}

/// Famille de profils du filtre : `tous`, `parent`, `eleve` ou `personnel`.
pub fn dans_le_filtre(l: &CompteEnAttenteDto, filtre: &str) -> bool {
    match filtre {
        "parent" | "eleve" => l.profil == filtre,
        "personnel" => l.profil != "parent" && l.profil != "eleve",
        _ => true,
    }
}

pub fn envoyable(l: &CompteEnAttenteDto) -> bool {
    l.etat == "a_envoyer"
}

pub fn libelle_etat(l: &CompteEnAttenteDto) -> &'static str {
    match l.etat.as_str() {
        "a_envoyer" if l.dernier_envoi.is_some() => "À relancer",
        "a_envoyer" => "À inviter",
        "recent" => "Lien envoyé il y a moins de 24 h",
        "adresse_manquante" => "Adresse e-mail manquante",
        "adresse_responsable" => "Adresse d'un responsable : saisir celle de l'élève",
        "adresse_partagee" => "Adresse portée par plusieurs fiches : à corriger ou fusionner",
        "adresse_deja_utilisee" => "Un compte a déjà cette adresse : à rattacher depuis la fiche",
        "invitation_en_cours" => "Invitation d'inscription déjà en cours",
        "compte_autre_fiche" => "A déjà un compte sous une autre fiche",
        _ => "À vérifier",
    }
}

/// Lignes à envoyer : affichées (filtre), envoyables et non décochées.
pub fn selection<'a>(
    lignes: &'a [CompteEnAttenteDto],
    filtre: &str,
    exclues: &BTreeSet<Uuid>,
) -> Vec<&'a CompteEnAttenteDto> {
    lignes
        .iter()
        .filter(|l| envoyable(l) && dans_le_filtre(l, filtre) && !exclues.contains(&l.id))
        .collect()
}

/// Découpe la sélection en envois d'au plus cinquante lignes.
pub fn paquets(choisies: &[&CompteEnAttenteDto]) -> Vec<EnvoiInvitationsDto> {
    choisies
        .chunks(PAQUET)
        .map(|c| {
            let mut d = EnvoiInvitationsDto::default();
            for l in c {
                match l.genre {
                    GenreEnAttente::Compte => d.comptes.push(l.id),
                    GenreEnAttente::EleveSansCompte => d.eleves.push(l.id),
                    GenreEnAttente::ResponsableSansCompte => d.responsables.push(l.id),
                }
            }
            d
        })
        .collect()
}

/// Compte rendu lisible ; `non_tentees` = lignes jamais demandées parce que l'envoi s'est arrêté.
pub fn bilan(resultats: &[ResultatInvitationDto], non_tentees: usize) -> String {
    let n = |c: &str| resultats.iter().filter(|r| r.resultat == c).count();
    let mut parts = vec![format!("{} invitation(s) envoyée(s)", n("envoyee"))];
    for (code, libelle) in [
        ("recente", "déjà envoyée(s) depuis moins de 24 h"),
        ("deja_active", "compte(s) déjà activé(s)"),
        ("adresse_manquante", "sans adresse e-mail"),
        ("adresse_responsable", "à l'adresse d'un responsable"),
        (
            "adresse_partagee",
            "à une adresse partagée par plusieurs fiches",
        ),
        ("adresse_deja_utilisee", "à l'adresse d'un compte existant"),
        (
            "invitation_en_cours",
            "avec une invitation d'inscription en cours",
        ),
        (
            "compte_autre_fiche",
            "avec déjà un compte sous une autre fiche",
        ),
        ("refusee", "non autorisée(s)"),
        ("echec", "en échec (à retenter)"),
    ] {
        if n(code) > 0 {
            parts.push(format!("{} {libelle}", n(code)));
        }
    }
    if non_tentees > 0 {
        parts.push(format!("{non_tentees} non tentée(s)"));
    }
    format!("{}.", parts.join(", "))
}

pub fn libelle_resultat_agent(code: &str) -> &'static str {
    match code {
        "a_envoyer" => "À inviter",
        "envoyee" => "Invitation envoyée",
        "adresse_manquante" => "Adresse e-mail manquante",
        "deja_un_acces" => "A déjà un accès",
        "non_autorisee" => "Non autorisée",
        "introuvable" => "Introuvable",
        "echec_envoi" => "Échec de l'envoi",
        _ => "À vérifier",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(n: u128, profil: &str, etat: &str, genre: GenreEnAttente) -> CompteEnAttenteDto {
        CompteEnAttenteDto {
            genre,
            id: Uuid::from_u128(n),
            nom: format!("Personne {n}"),
            profil: profil.into(),
            courriel: Some("a@exemple.fr".into()),
            dernier_envoi: None,
            lien_expire_le: None,
            etat: etat.into(),
        }
    }

    #[test]
    fn seules_les_lignes_affichees_envoyables_et_cochees_partent() {
        let l = vec![
            ligne(1, "parent", "a_envoyer", GenreEnAttente::Compte),
            ligne(2, "parent", "recent", GenreEnAttente::Compte),
            ligne(3, "eleve", "a_envoyer", GenreEnAttente::EleveSansCompte),
            ligne(4, "prof", "a_envoyer", GenreEnAttente::Compte),
            ligne(5, "parent", "a_envoyer", GenreEnAttente::Compte),
        ];
        let exclues = BTreeSet::from([Uuid::from_u128(5)]);
        let ids = |f: &str| {
            selection(&l, f, &exclues)
                .iter()
                .map(|x| x.id.as_u128())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("tous"), vec![1, 3, 4]);
        assert_eq!(ids("parent"), vec![1]);
        assert_eq!(ids("personnel"), vec![4]);
    }

    #[test]
    fn les_envois_font_cinquante_lignes_au_plus_et_separent_les_genres() {
        let l: Vec<_> = (0..120)
            .map(|i| {
                let g = if i % 2 == 0 {
                    GenreEnAttente::Compte
                } else {
                    GenreEnAttente::EleveSansCompte
                };
                ligne(i, "parent", "a_envoyer", g)
            })
            .collect();
        let p = paquets(&l.iter().collect::<Vec<_>>());
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].comptes.len() + p[0].eleves.len(), 50);
        assert_eq!(p[2].comptes.len() + p[2].eleves.len(), 20);
    }

    #[test]
    fn le_bilan_dit_ce_qui_n_est_pas_parti() {
        let r = |c: &str| ResultatInvitationDto {
            id: Uuid::nil(),
            resultat: c.into(),
        };
        let t = bilan(&[r("envoyee"), r("envoyee"), r("echec")], 3);
        assert_eq!(
            t,
            "2 invitation(s) envoyée(s), 1 en échec (à retenter), 3 non tentée(s)."
        );
    }
}
