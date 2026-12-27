//! Règles pures de la visio (R-VI1 à R-VI42). Aucune base ni réseau : tout ce qui se calcule se teste ici.

use crate::cadres::{cadre, ATTENTE_TARDIVE_MIN};
use crate::vocab::{CauseFermeture, Contexte, EtatSalle, Qualite, RoleSalle, StatutPresence};
use chrono::{DateTime, Duration, Utc};
use std::fmt;

/// Ouverture avant l'horaire (S-3303) et fermeture après l'horaire (S-3304, R-VI10), en minutes.
pub const OUVERTURE_ANTICIPEE_MIN: i64 = 10;
pub const FERMETURE_TOLERANCE_MIN: i64 = 15;
/// Durée pendant laquelle un jeton permet de se connecter (R-VI2).
pub const VALIDITE_JETON_SECONDES: i64 = 120;
/// Une salle de séance où aucun élève n'est entré se ferme après ce délai (VIS-274).
pub const AUCUN_ELEVE_MIN: i64 = 15;
/// Les entrées et sorties détaillées d'un élève s'effacent après ce nombre de jours (R-VI41).
pub const PURGE_DETAIL_JOURS: i64 = 30;
/// Part minimale du temps de session passée connecté pour être proposé « présent » (pourcentage).
pub const PRESENCE_MIN_POURCENT: i64 = 50;

/// Refus d'une règle, message **sans donnée personnelle**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    SalleFermee,
    PasEncoreOuverte,
    NonAttendu,
    Exclu,
    EleveInterdit,
    SansAdulte,
    ExterieurAvecEleves,
    RoleInterdit,
    CameraImposee,
    EnregistrementInterdit,
    EnregistrementDesactive,
    AccordManquant,
    ChatPriveInterdit,
    ActivationInterdite,
    InvitationNonVerifiee,
}

impl Refus {
    pub fn message(self) -> &'static str {
        match self {
            Refus::SalleFermee => "la salle est fermée",
            Refus::PasEncoreOuverte => "la salle n'est pas encore ouverte",
            Refus::NonAttendu => "vous n'êtes pas attendu dans cette salle",
            Refus::Exclu => "vous ne pouvez plus rejoindre cette session",
            Refus::EleveInterdit => "les élèves ne sont pas admis dans ce type de salle",
            Refus::SansAdulte => "une salle avec des élèves exige un adulte de l'établissement",
            Refus::ExterieurAvecEleves => {
                "un extérieur ne peut pas être avec des élèves sans adulte de l'établissement"
            }
            Refus::RoleInterdit => "ce rôle n'est pas permis pour cette personne",
            Refus::CameraImposee => "la caméra ne peut pas être imposée à un élève",
            Refus::EnregistrementInterdit => "l'enregistrement est interdit dans ce contexte",
            Refus::EnregistrementDesactive => {
                "l'enregistrement n'est pas activé pour cet établissement"
            }
            Refus::AccordManquant => "l'accord d'enregistrement manque",
            Refus::ChatPriveInterdit => "un élève n'écrit en privé qu'à l'hôte",
            Refus::ActivationInterdite => "l'hôte ne peut qu'éteindre, jamais activer",
            Refus::InvitationNonVerifiee => "l'invité doit être vérifié par un code",
        }
    }
}
impl fmt::Display for Refus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// Fenêtre d'ouverture de la salle d'une session : de `début − 10 min` à `fin + 15 min` (§8.3, §8.5).
pub fn fenetre(debut: DateTime<Utc>, fin: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    (
        debut - Duration::minutes(OUVERTURE_ANTICIPEE_MIN),
        fin + Duration::minutes(FERMETURE_TOLERANCE_MIN),
    )
}

/// État de la salle à cet instant, selon l'horaire seul.
pub fn etat_a(maintenant: DateTime<Utc>, debut: DateTime<Utc>, fin: DateTime<Utc>) -> EtatSalle {
    let (ouvre, ferme) = fenetre(debut, fin);
    if maintenant < ouvre {
        EtatSalle::Prete
    } else if maintenant < ferme {
        EtatSalle::Ouverte
    } else {
        EtatSalle::Fermee
    }
}

/// Salle d'attente exigée ? (R-VI8 : tout extérieur ; cadre du contexte ; entrée tardive d'une séance.)
pub fn attente_exigee(
    c: Contexte,
    q: Qualite,
    maintenant: DateTime<Utc>,
    debut: DateTime<Utc>,
) -> bool {
    let k = cadre(c);
    k.attente_pour_tous
        || q.est_exterieur()
        || (k.attente_tardive && maintenant > debut + Duration::minutes(ATTENTE_TARDIVE_MIN))
}

/// État des médias et pouvoirs à l'entrée (R-VI6, R-VI7, R-VI2 : droits minimaux du rôle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entree {
    pub micro_coupe: bool,
    pub camera_coupee: bool,
    pub peut_publier: bool,
    pub peut_partager_ecran: bool,
    pub peut_moderer: bool,
}

pub fn entree_pour(q: Qualite, role: RoleSalle) -> Entree {
    let eleve = q.est_eleve_mineur();
    match role {
        RoleSalle::Hote | RoleSalle::Cohote => Entree {
            micro_coupe: false,
            camera_coupee: false,
            peut_publier: true,
            peut_partager_ecran: true,
            peut_moderer: true,
        },
        RoleSalle::Intervenant => Entree {
            micro_coupe: eleve,
            camera_coupee: eleve,
            peut_publier: true,
            peut_partager_ecran: !eleve,
            peut_moderer: false,
        },
        RoleSalle::Participant => Entree {
            micro_coupe: eleve,
            camera_coupee: eleve,
            peut_publier: true,
            peut_partager_ecran: false,
            peut_moderer: false,
        },
        RoleSalle::Observateur => Entree {
            micro_coupe: true,
            camera_coupee: true,
            peut_publier: false,
            peut_partager_ecran: false,
            peut_moderer: false,
        },
    }
}

/// Un rôle est-il permis pour cette qualité ? Hôte et co-hôte : adultes de l'établissement seulement ;
/// un extérieur est `intervenant` ou `observateur` (§10) ; un élève n'est jamais intervenant.
pub fn role_permis(q: Qualite, role: RoleSalle) -> Result<(), Refus> {
    let ok = match role {
        RoleSalle::Hote | RoleSalle::Cohote => q.est_adulte_etablissement(),
        RoleSalle::Intervenant | RoleSalle::Observateur => true,
        RoleSalle::Participant => !q.est_exterieur(),
    };
    if ok {
        Ok(())
    } else {
        Err(Refus::RoleInterdit)
    }
}

/// Demande d'entrée (R-VI1, R-VI3, R-VI4) : le jeton n'est émis que si le contrôle passe.
pub struct DemandeEntree {
    pub contexte: Contexte,
    pub qualite: Qualite,
    pub role: RoleSalle,
    /// La personne figure parmi les participants attendus **lus à la date** dans le contexte (R-VI4).
    pub attendu: bool,
    pub exclu_de_la_session: bool,
    pub maintenant: DateTime<Utc>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

pub fn controler_entree(d: &DemandeEntree) -> Result<(), Refus> {
    match etat_a(d.maintenant, d.debut, d.fin) {
        EtatSalle::Prete => return Err(Refus::PasEncoreOuverte),
        EtatSalle::Fermee => return Err(Refus::SalleFermee),
        EtatSalle::Ouverte => {}
    }
    if d.exclu_de_la_session {
        return Err(Refus::Exclu);
    }
    if !d.attendu {
        return Err(Refus::NonAttendu);
    }
    if d.qualite.est_eleve_mineur() && !cadre(d.contexte).eleves_admis {
        return Err(Refus::EleveInterdit);
    }
    role_permis(d.qualite, d.role)
}

/// Composition d'une salle (R-VI11, R-VI13, R-VI18) : à contrôler à chaque entrée et à chaque départ.
pub fn composition_valide(c: Contexte, presents: &[Qualite]) -> Result<(), Refus> {
    let k = cadre(c);
    let eleves = presents.iter().any(|q| q.est_eleve_mineur());
    let adulte = presents.iter().any(|q| q.est_adulte_etablissement());
    let exterieur = presents.iter().any(|q| q.est_exterieur());
    if eleves && !k.eleves_admis {
        return Err(Refus::EleveInterdit);
    }
    // La salle d'essai n'a qu'une personne : un élève seul n'est pas « entre élèves » (VIS-252).
    if c == Contexte::Essai && presents.len() <= 1 {
        return Ok(());
    }
    if eleves && !adulte {
        return Err(if exterieur {
            Refus::ExterieurAvecEleves
        } else {
            Refus::SansAdulte
        });
    }
    Ok(())
}

/// Cause de fermeture à cet instant, s'il y en a une : l'horaire (R-VI10) ; le départ du dernier adulte d'une
/// salle avec élèves (R-VI12) ; une séance où aucun élève n'est entré 15 minutes après le début (VIS-274).
pub fn cause_fermeture(
    c: Contexte,
    presents: &[Qualite],
    maintenant: DateTime<Utc>,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    un_eleve_est_deja_entre: bool,
) -> Option<CauseFermeture> {
    if maintenant >= fenetre(debut, fin).1 {
        return Some(CauseFermeture::Horaire);
    }
    if composition_valide(c, presents).is_err() {
        return Some(CauseFermeture::DernierAdulte);
    }
    if c == Contexte::Seance
        && !un_eleve_est_deja_entre
        && maintenant >= debut + Duration::minutes(AUCUN_ELEVE_MIN)
        && !presents.iter().any(|q| q.est_eleve_mineur())
    {
        return Some(CauseFermeture::AucunEleve);
    }
    None
}

/// Modération : l'hôte éteint, il n'active jamais (R-VI16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GesteMedia {
    EteindreMicro,
    EteindreCamera,
    ActiverMicro,
    ActiverCamera,
}

pub fn geste_permis(role_acteur: RoleSalle, g: GesteMedia) -> Result<(), Refus> {
    if !matches!(role_acteur, RoleSalle::Hote | RoleSalle::Cohote) {
        return Err(Refus::RoleInterdit);
    }
    match g {
        GesteMedia::EteindreMicro | GesteMedia::EteindreCamera => Ok(()),
        GesteMedia::ActiverMicro | GesteMedia::ActiverCamera => Err(Refus::ActivationInterdite),
    }
}

/// Aucune règle n'impose la caméra à un élève (R-VI7) : toute exigence « caméra obligatoire » est refusée.
pub fn exiger_camera(q: Qualite) -> Result<(), Refus> {
    if q.est_eleve_mineur() {
        Err(Refus::CameraImposee)
    } else {
        Ok(())
    }
}

/// Un élève n'écrit en privé qu'à l'hôte ou au co-hôte, jamais à un autre élève (R-VI14).
pub fn chat_prive_permis(
    emetteur: Qualite,
    destinataire_role: RoleSalle,
    destinataire: Qualite,
) -> Result<(), Refus> {
    if emetteur.est_eleve_mineur()
        && !(matches!(destinataire_role, RoleSalle::Hote | RoleSalle::Cohote)
            && destinataire.est_adulte_etablissement())
    {
        return Err(Refus::ChatPriveInterdit);
    }
    Ok(())
}

/// Un invité sans compte n'entre que s'il est vérifié par un code envoyé au moyen de contact **connu du cœur**
/// (R-VI40) ; jamais vers une adresse saisie sans vérification.
pub fn invitation_valide(verifie_par_code: bool, moyen_connu_du_coeur: bool) -> Result<(), Refus> {
    if verifie_par_code && moyen_connu_du_coeur {
        Ok(())
    } else {
        Err(Refus::InvitationNonVerifiee)
    }
}

/// Ce qui est capté par un enregistrement (R-VI22, R-VI23).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Captation {
    EcranEtVoixHote,
    SalleAvecAccords,
}

pub struct Accord {
    pub qualite: Qualite,
    pub accord: bool,
}

fn manque(a: &Accord) -> bool {
    matches!(a.qualite, Qualite::Eleve | Qualite::EleveMajeur) && !a.accord
}

/// Décision d'enregistrement : désactivé par défaut ; impossible hors des contextes permis ; avec accord du
/// socle 18 pour chaque élève capté. Rend les indices des élèves à **exclure** de la captation.
pub fn decision_enregistrement(
    c: Contexte,
    reglage_etablissement: bool,
    demande: Captation,
    accords: &[Accord],
) -> Result<Vec<usize>, Refus> {
    if !cadre(c).enregistrement_possible {
        return Err(Refus::EnregistrementInterdit);
    }
    if !reglage_etablissement {
        return Err(Refus::EnregistrementDesactive);
    }
    if demande == Captation::EcranEtVoixHote {
        return Ok(Vec::new());
    }
    Ok(accords
        .iter()
        .enumerate()
        .filter(|(_, a)| manque(a))
        .map(|(i, _)| i)
        .collect())
}

/// Variante où l'hôte renonce plutôt que d'exclure : refuse si un seul accord manque.
pub fn enregistrement_sans_exclusion(accords: &[Accord]) -> Result<(), Refus> {
    if accords.iter().any(manque) {
        Err(Refus::AccordManquant)
    } else {
        Ok(())
    }
}

/// Résumé de présence d'un élève, **proposé** au socle 12, jamais écrit (R-VI20) ; caméra éteinte = présent (R-VI21).
/// `entree_apres_debut_min` : `None` si jamais connecté.
pub fn statut_presence(
    minutes_connecte: i64,
    duree_session_min: i64,
    entree_apres_debut_min: Option<i64>,
    sortie_avant_fin_min: i64,
    retard_seuil_min: i64,
) -> StatutPresence {
    let Some(entree) = entree_apres_debut_min else {
        return StatutPresence::JamaisConnecte;
    };
    if minutes_connecte <= 0 {
        return StatutPresence::JamaisConnecte;
    }
    if duree_session_min > 0 && minutes_connecte * 100 < duree_session_min * PRESENCE_MIN_POURCENT {
        return StatutPresence::SortiTot;
    }
    if entree > retard_seuil_min {
        StatutPresence::Retard
    } else if sortie_avant_fin_min > retard_seuil_min {
        StatutPresence::SortiTot
    } else {
        StatutPresence::Present
    }
}

/// Date d'effacement des entrées et sorties détaillées d'un élève (R-VI41).
pub fn purge_detail_le(fin_session: DateTime<Utc>) -> DateTime<Utc> {
    fin_session + Duration::days(PURGE_DETAIL_JOURS)
}

/// Nom opaque de la salle côté serveur média (R-VI31) : jamais de donnée personnelle ni de titre.
pub fn nom_media(cle: uuid::Uuid) -> String {
    format!("s-{}", cle.simple())
}

/// Titre affiché : neutre pour les permanences des boîtes C3 (R-VI34), sinon le titre fourni, borné.
pub fn titre_affiche(c: Contexte, titre: &str) -> String {
    if cadre(c).titre_neutre {
        "Entretien".to_string()
    } else {
        titre.trim().chars().take(120).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2027, 2, 3, h, m, 0).unwrap()
    }
    fn demande(c: Contexte, q: Qualite, role: RoleSalle) -> DemandeEntree {
        DemandeEntree {
            contexte: c,
            qualite: q,
            role,
            attendu: true,
            exclu_de_la_session: false,
            maintenant: t(9, 5),
            debut: t(9, 0),
            fin: t(10, 0),
        }
    }

    #[test]
    fn fenetre_et_etat() {
        assert_eq!(etat_a(t(8, 49), t(9, 0), t(10, 0)), EtatSalle::Prete);
        assert_eq!(etat_a(t(8, 50), t(9, 0), t(10, 0)), EtatSalle::Ouverte);
        assert_eq!(etat_a(t(10, 14), t(9, 0), t(10, 0)), EtatSalle::Ouverte);
        assert_eq!(etat_a(t(10, 15), t(9, 0), t(10, 0)), EtatSalle::Fermee);
    }

    #[test]
    fn entree_controlee() {
        assert_eq!(
            controler_entree(&demande(
                Contexte::Seance,
                Qualite::Eleve,
                RoleSalle::Participant
            )),
            Ok(())
        );
        let mut d = demande(Contexte::Seance, Qualite::Eleve, RoleSalle::Participant);
        d.attendu = false;
        assert_eq!(controler_entree(&d), Err(Refus::NonAttendu));
        d.attendu = true;
        d.exclu_de_la_session = true;
        assert_eq!(controler_entree(&d), Err(Refus::Exclu));
        d.exclu_de_la_session = false;
        d.maintenant = t(8, 0);
        assert_eq!(controler_entree(&d), Err(Refus::PasEncoreOuverte));
        d.maintenant = t(11, 0);
        assert_eq!(controler_entree(&d), Err(Refus::SalleFermee));
        assert_eq!(
            controler_entree(&demande(
                Contexte::Fil,
                Qualite::Eleve,
                RoleSalle::Participant
            )),
            Err(Refus::EleveInterdit)
        );
        assert_eq!(
            controler_entree(&demande(Contexte::Seance, Qualite::Eleve, RoleSalle::Hote)),
            Err(Refus::RoleInterdit)
        );
        assert_eq!(
            controler_entree(&demande(
                Contexte::Seance,
                Qualite::Exterieur,
                RoleSalle::Cohote
            )),
            Err(Refus::RoleInterdit)
        );
        assert_eq!(
            controler_entree(&demande(
                Contexte::Seance,
                Qualite::Exterieur,
                RoleSalle::Participant
            )),
            Err(Refus::RoleInterdit)
        );
        assert_eq!(
            controler_entree(&demande(
                Contexte::Rdv,
                Qualite::Exterieur,
                RoleSalle::Intervenant
            )),
            Ok(())
        );
    }

    #[test]
    fn eleve_entre_micro_et_camera_coupes() {
        let e = entree_pour(Qualite::Eleve, RoleSalle::Participant);
        assert!(e.micro_coupe && e.camera_coupee && !e.peut_partager_ecran && !e.peut_moderer);
        let p = entree_pour(Qualite::Personnel, RoleSalle::Hote);
        assert!(!p.micro_coupe && p.peut_moderer && p.peut_partager_ecran);
        assert!(!entree_pour(Qualite::Personnel, RoleSalle::Observateur).peut_publier);
        assert_eq!(exiger_camera(Qualite::Eleve), Err(Refus::CameraImposee));
        assert_eq!(exiger_camera(Qualite::Personnel), Ok(()));
    }

    #[test]
    fn salle_d_attente() {
        let d = t(9, 0);
        assert!(!attente_exigee(
            Contexte::Seance,
            Qualite::Eleve,
            t(9, 5),
            d
        ));
        assert!(!attente_exigee(
            Contexte::Seance,
            Qualite::Eleve,
            t(9, 10),
            d
        ));
        assert!(
            attente_exigee(Contexte::Seance, Qualite::Eleve, t(9, 11), d),
            "entrée tardive"
        );
        assert!(
            attente_exigee(Contexte::Seance, Qualite::Exterieur, t(9, 0), d),
            "R-VI8"
        );
        assert!(
            attente_exigee(Contexte::Seance, Qualite::ParentSansCompte, t(9, 0), d),
            "R-VI8"
        );
        assert!(attente_exigee(
            Contexte::Rdv,
            Qualite::Personnel,
            t(9, 0),
            d
        ));
        assert!(!attente_exigee(
            Contexte::Fil,
            Qualite::Personnel,
            t(9, 30),
            d
        ));
    }

    #[test]
    fn composition_des_salles() {
        use Qualite::*;
        assert_eq!(
            composition_valide(Contexte::Seance, &[Eleve, Eleve]),
            Err(Refus::SansAdulte),
            "R-VI11"
        );
        assert_eq!(
            composition_valide(Contexte::Seance, &[Eleve, Exterieur]),
            Err(Refus::ExterieurAvecEleves),
            "R-VI18"
        );
        assert_eq!(
            composition_valide(Contexte::Seance, &[Eleve, Exterieur, Personnel]),
            Ok(())
        );
        assert_eq!(
            composition_valide(Contexte::Fil, &[Personnel, Eleve]),
            Err(Refus::EleveInterdit)
        );
        assert_eq!(
            composition_valide(Contexte::Fil, &[Personnel, Personnel]),
            Ok(())
        );
        assert_eq!(
            composition_valide(Contexte::Seance, &[EleveMajeur, EleveMajeur]),
            Ok(())
        );
    }

    #[test]
    fn fermeture() {
        use Qualite::*;
        let (d, f) = (t(9, 0), t(10, 0));
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Personnel, Eleve], t(9, 30), d, f, true),
            None
        );
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Eleve], t(9, 30), d, f, true),
            Some(CauseFermeture::DernierAdulte)
        );
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Personnel, Eleve], t(10, 15), d, f, true),
            Some(CauseFermeture::Horaire)
        );
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Personnel], t(9, 14), d, f, false),
            None
        );
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Personnel], t(9, 15), d, f, false),
            Some(CauseFermeture::AucunEleve)
        );
        assert_eq!(
            cause_fermeture(Contexte::Seance, &[Personnel], t(9, 40), d, f, true),
            None
        );
        assert_eq!(
            cause_fermeture(Contexte::Rdv, &[Personnel], t(9, 40), d, f, false),
            None
        );
    }

    #[test]
    fn moderation_eteint_sans_activer() {
        assert_eq!(
            geste_permis(RoleSalle::Hote, GesteMedia::EteindreCamera),
            Ok(())
        );
        assert_eq!(
            geste_permis(RoleSalle::Cohote, GesteMedia::EteindreMicro),
            Ok(())
        );
        assert_eq!(
            geste_permis(RoleSalle::Hote, GesteMedia::ActiverCamera),
            Err(Refus::ActivationInterdite)
        );
        assert_eq!(
            geste_permis(RoleSalle::Hote, GesteMedia::ActiverMicro),
            Err(Refus::ActivationInterdite)
        );
        assert_eq!(
            geste_permis(RoleSalle::Participant, GesteMedia::EteindreMicro),
            Err(Refus::RoleInterdit)
        );
    }

    #[test]
    fn chat_prive() {
        use Qualite::*;
        assert_eq!(chat_prive_permis(Eleve, RoleSalle::Hote, Personnel), Ok(()));
        assert_eq!(
            chat_prive_permis(Eleve, RoleSalle::Participant, Eleve),
            Err(Refus::ChatPriveInterdit)
        );
        assert_eq!(
            chat_prive_permis(Eleve, RoleSalle::Intervenant, Exterieur),
            Err(Refus::ChatPriveInterdit)
        );
        assert_eq!(
            chat_prive_permis(Personnel, RoleSalle::Participant, Eleve),
            Ok(())
        );
    }

    #[test]
    fn invitation_verifiee() {
        assert_eq!(invitation_valide(true, true), Ok(()));
        assert_eq!(
            invitation_valide(false, true),
            Err(Refus::InvitationNonVerifiee)
        );
        assert_eq!(
            invitation_valide(true, false),
            Err(Refus::InvitationNonVerifiee)
        );
    }

    #[test]
    fn enregistrement() {
        let acc = [
            Accord {
                qualite: Qualite::Eleve,
                accord: true,
            },
            Accord {
                qualite: Qualite::Eleve,
                accord: false,
            },
            Accord {
                qualite: Qualite::EleveMajeur,
                accord: false,
            },
        ];
        for c in [
            Contexte::Rdv,
            Contexte::Permanence,
            Contexte::Conseil,
            Contexte::Fil,
            Contexte::Instance,
        ] {
            assert_eq!(
                decision_enregistrement(c, true, Captation::EcranEtVoixHote, &[]),
                Err(Refus::EnregistrementInterdit),
                "{c:?}"
            );
        }
        assert_eq!(
            decision_enregistrement(Contexte::Seance, false, Captation::EcranEtVoixHote, &[]),
            Err(Refus::EnregistrementDesactive)
        );
        assert_eq!(
            decision_enregistrement(Contexte::Seance, true, Captation::EcranEtVoixHote, &acc),
            Ok(vec![])
        );
        assert_eq!(
            decision_enregistrement(Contexte::Seance, true, Captation::SalleAvecAccords, &acc),
            Ok(vec![1, 2])
        );
        assert_eq!(
            enregistrement_sans_exclusion(&acc),
            Err(Refus::AccordManquant)
        );
        assert_eq!(enregistrement_sans_exclusion(&acc[..1]), Ok(()));
    }

    #[test]
    fn presence_proposee() {
        assert_eq!(
            statut_presence(0, 60, None, 0, 10),
            StatutPresence::JamaisConnecte
        );
        assert_eq!(
            statut_presence(55, 60, Some(2), 3, 10),
            StatutPresence::Present
        );
        assert_eq!(
            statut_presence(45, 60, Some(15), 0, 10),
            StatutPresence::Retard
        );
        assert_eq!(
            statut_presence(40, 60, Some(0), 20, 10),
            StatutPresence::SortiTot
        );
        assert_eq!(
            statut_presence(10, 60, Some(0), 0, 10),
            StatutPresence::SortiTot
        );
    }

    #[test]
    fn conservation_et_noms() {
        assert_eq!(purge_detail_le(t(10, 0)) - t(10, 0), Duration::days(30));
        let n = nom_media(uuid::Uuid::nil());
        assert!(n.starts_with("s-") && n.len() == 34);
        assert_eq!(
            titre_affiche(Contexte::Permanence, "Mme Dupont, Léa"),
            "Entretien"
        );
        assert_eq!(
            titre_affiche(Contexte::Seance, "  Maths 3e B "),
            "Maths 3e B"
        );
        assert_eq!(VALIDITE_JETON_SECONDES, 120);
    }
}
