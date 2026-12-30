//! Socle 29, lot P10 (POR-223, POR-264) : « voir comme un parent », sur des données **inventées**.
//!
//! L'établissement vérifie l'ordre des tuiles, les raccourcis et les liens d'un profil sans jamais ouvrir l'accueil
//! d'une vraie personne : les noms, nombres et horaires ci-dessous sont écrits dans ce fichier.

use crate::portail::pluriel;
use crate::service::{EntDbError, PgEnt};
use chrono::NaiveDate;
use ent_types::portail::{
    ActionPortail, EtatTuile, LignePortail, PortailAujourdhui, ProfilPortail, TonLigne,
    TuilePortail,
};
use ent_types::portail_perso::{composer, tuiles_du_profil};
use uuid::Uuid;

fn ligne(libelle: &str, detail: &str, ton: TonLigne) -> LignePortail {
    LignePortail {
        libelle: libelle.into(),
        detail: (!detail.is_empty()).then(|| detail.into()),
        ton,
        lien: None,
    }
}

/// Une tuile d'exemple. Le nombre et les lignes sont fixes : deux ouvertures donnent la même page.
fn tuile(code: &str, titre: &str, profil: ProfilPortail) -> TuilePortail {
    use TonLigne::*;
    let (largeur, nombre, principal, lignes): (u8, Option<i64>, String, Vec<LignePortail>) =
        match code {
            "afaire.famille" => (
                4,
                Some(2),
                pluriel(2, "chose à faire", "choses à faire"),
                vec![
                    ligne("1 absence à justifier", "", Attention),
                    ligne("1 document à signer", "", Attention),
                ],
            ),
            "edt.enfants" => (
                8,
                None,
                String::new(),
                vec![
                    ligne("08:05 Mathématiques · 4B (Camille)", "salle 12", Neutre),
                    ligne("09:00 Anglais · 4B (Camille)", "annulé", Alerte),
                    ligne("08:05 Français · 6A (Noé)", "salle 4", Neutre),
                ],
            ),
            "edt.journee" if profil == ProfilPortail::Eleve => (
                8,
                None,
                "5 cours aujourd'hui".into(),
                vec![
                    ligne("08:05 Mathématiques", "salle 12", Neutre),
                    ligne("09:00 Anglais", "salle 7", Neutre),
                ],
            ),
            "edt.journee" => (
                8,
                Some(1),
                pluriel(1, "appel à faire", "appels à faire"),
                vec![
                    ligne("08:05 4B · Mathématiques", "appel fait · salle 12", Neutre),
                    ligne(
                        "10:10 6A · Mathématiques",
                        "appel à faire · salle 12",
                        Attention,
                    ),
                ],
            ),
            "vs.jour" => (
                8,
                Some(3),
                pluriel(3, "point à traiter", "points à traiter"),
                vec![
                    ligne("14 absents aujourd'hui", "", Neutre),
                    ligne("2 appels non faits", "", Attention),
                    ligne("1 justificatif à trancher", "", Attention),
                ],
            ),
            "messagerie.non_lus" => (
                4,
                Some(1),
                pluriel(1, "conversation non lue", "conversations non lues"),
                vec![],
            ),
            "annonces.une" => (
                8,
                None,
                String::new(),
                vec![ligne("Portes ouvertes samedi (exemple)", "", Neutre)],
            ),
            "sorties.famille" => (
                4,
                None,
                "Visite du musée (exemple)".into(),
                vec![ligne(
                    "Camille · du 12/03",
                    "Devant le portail, 8 h",
                    Neutre,
                )],
            ),
            "notes.geste" => (
                4,
                None,
                "Les notes s'affichent à votre demande.".into(),
                vec![],
            ),
            "rappels.miens" => (
                4,
                Some(1),
                pluriel(1, "rappel à faire", "rappels à faire"),
                vec![ligne("Acheter la calculatrice", "", Neutre)],
            ),
            _ => (
                4,
                Some(2),
                pluriel(2, "élément à traiter", "éléments à traiter"),
                vec![],
            ),
        };
    let mut t = TuilePortail::nouvelle(code, titre, largeur);
    t.etat = EtatTuile::Ok;
    t.nombre = nombre;
    t.principal = (!principal.is_empty()).then_some(principal);
    t.lignes = lignes;
    t.sur_geste = code == "notes.geste";
    t
}

/// Page d'exemple d'un profil, avec les réglages de l'établissement.
pub fn page_fictive(
    profil: ProfilPortail,
    jour: NaiveDate,
    modele: &[String],
    raccourcis: Vec<ActionPortail>,
    liens: Vec<ActionPortail>,
) -> PortailAujourdhui {
    let tuiles = tuiles_du_profil(profil)
        .map(|t| tuile(t.code, t.titre, profil))
        .collect();
    let mut p = PortailAujourdhui::vide(profil, jour, composer(tuiles, modele, &[]));
    p.raccourcis = raccourcis;
    p.liens = liens;
    p.fictif = true;
    p
}

impl PgEnt {
    /// « Voir comme » : droit de composer l'accueil, aucune lecture d'une personne.
    pub async fn portail_voir_comme(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: ProfilPortail,
        jour: NaiveDate,
    ) -> Result<PortailAujourdhui, EntDbError> {
        let m = self.portail_modele(etab, acteur, role, profil).await?;
        let ordre: Vec<String> = if m.personnalise {
            m.tuiles.into_iter().map(|t| t.code).collect()
        } else {
            vec![]
        };
        // Compte nul : la composition ne trouve ni disposition ni langue personnelles.
        let c = self.portail_composition(etab, Uuid::nil(), profil).await?;
        Ok(page_fictive(profil, jour, &ordre, c.raccourcis, c.liens))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::portail_perso::PROFILS;

    #[test]
    fn chaque_profil_a_son_exemple_annonce_comme_fictif() {
        let jour = NaiveDate::from_ymd_opt(2026, 11, 12).unwrap();
        for (p, c, _) in PROFILS {
            let page = page_fictive(p, jour, &["annonces.une".into()], vec![], vec![]);
            assert!(page.fictif, "{c}");
            assert_eq!(
                page.tuiles[0].code, "annonces.une",
                "{c} : l'ordre choisi s'applique"
            );
            assert_eq!(page.tuiles.len(), tuiles_du_profil(p).count());
        }
    }
}
