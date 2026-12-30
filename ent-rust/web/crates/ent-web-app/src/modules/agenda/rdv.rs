//! Mes rendez-vous (socle 19, lot AG4) : la liste des rendez-vous de la personne connectée (hôte,
//! participant ou simplement informé), le choix d'un créneau proposé, le refus, l'annulation, le
//! « je ne peux plus » et, pour l'hôte, la proposition de créneaux et le marquage honoré / non venu.
//!
//! Aucune règle ici : droits, délais, confidentialité de la nature restreinte et information des
//! responsables (R-AG12) sont décidés par le serveur, qui renvoie une projection déjà minimisée.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::agenda::{
    ChoixCreneau, CreneauPropose, MarquerRdv, MotifRdv, ProposerCreneaux, RdvVue,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Squelette, Taille, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::campagnes::ReserverEnCampagne;
use super::rdv_creation::{DemanderUnRendezVous, ProposerUnRendezVous};
use super::soiree::MaSoiree;
use crate::modules::visio::modele::page_salle;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, lire_heure, paris_vers_utc};

pub fn libelle_statut_rdv(statut: &str) -> &'static str {
    match statut {
        "demande" => "Demande envoyée",
        "propose" => "Créneaux proposés",
        "confirme" => "Confirmé",
        "honore" => "Tenu",
        "non_venu" => "Non venu",
        "annule" => "Annulé",
        "refuse" => "Refusé",
        "a_revoir" => "À revoir",
        _ => "—",
    }
}

pub fn ton_statut_rdv(statut: &str) -> TonEtat {
    match statut {
        "confirme" | "honore" => TonEtat::Ok,
        "demande" | "propose" | "a_revoir" => TonEtat::Avertissement,
        "annule" | "refuse" | "non_venu" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature_rdv(nature: &str) -> &'static str {
    match nature {
        "scolaire" => "Rendez-vous scolaire",
        "vie_scolaire" => "Vie scolaire",
        "direction" => "Direction",
        "orientation" => "Orientation",
        "convocation" => "Convocation",
        "psychologue" => "Psychologue",
        "infirmerie" => "Infirmerie",
        "social" => "Service social",
        "disciplinaire" => "Entretien disciplinaire",
        "protection" => "Protection de l'enfance",
        _ => "Rendez-vous",
    }
}

pub fn libelle_motif_rdv(motif: &str) -> &'static str {
    match motif {
        "resultats" => "Résultats",
        "comportement" => "Comportement",
        "assiduite" => "Assiduité",
        "orientation" => "Orientation",
        "organisation" => "Organisation",
        "sante_logistique" => "Santé (logistique)",
        _ => "Autre motif",
    }
}

pub fn libelle_modalite_rdv(modalite: &str) -> &'static str {
    match modalite {
        "sur_place" => "Sur place",
        "visio" => "En visio",
        "telephone" => "Par téléphone",
        _ => "Modalité à préciser",
    }
}

/// Horaire affiché (fuseau de l'établissement) ; vide pour une personne simplement informée (R-AG12).
pub fn horaire_rdv(r: &RdvVue) -> String {
    match (r.debut, r.informe_seulement) {
        (Some(d), false) => date_heure_paris(d),
        _ => String::new(),
    }
}

/// Le rendez-vous attend-il un choix de la personne (liste de créneaux et pas hôte) ?
pub fn attend_mon_choix(r: &RdvVue) -> bool {
    r.statut == "propose" && !r.je_suis_hote && !r.informe_seulement && !r.propositions.is_empty()
}

/// L'hôte doit-il proposer des créneaux (demande reçue ou rendez-vous à revoir) ?
pub fn attend_mes_creneaux(r: &RdvVue) -> bool {
    r.je_suis_hote && matches!(r.statut.as_str(), "demande" | "a_revoir")
}

/// Rendez-vous actif que l'on peut annuler ou dont on peut se dégager.
pub fn est_a_venir(r: &RdvVue) -> bool {
    r.statut == "confirme" && !r.informe_seulement
}

pub fn peut_refuser(r: &RdvVue) -> bool {
    r.je_suis_hote && r.statut == "demande"
}

/// Plusieurs rendez-vous : ceux qui attendent une action d'abord, puis par date, les clos à la fin.
pub fn trier_rdv(mut l: Vec<RdvVue>) -> Vec<RdvVue> {
    fn rang(r: &RdvVue) -> u8 {
        if attend_mon_choix(r) || attend_mes_creneaux(r) {
            0
        } else if r.statut == "confirme" {
            1
        } else if matches!(r.statut.as_str(), "demande" | "propose" | "a_revoir") {
            2
        } else {
            3
        }
    }
    l.sort_by_key(|r| (rang(r), r.debut));
    l
}

/// Un créneau saisi (jour, heure de début, heure de fin, heures de Paris) vers un `CreneauPropose`.
pub fn composer_creneau(jour: &str, debut: &str, fin: &str) -> Result<CreneauPropose, String> {
    let j = NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
        .map_err(|_| "Choisissez le jour du rendez-vous.".to_string())?;
    let d = lire_heure(debut).ok_or("Heure de début invalide.")?;
    let f = lire_heure(fin).ok_or("Heure de fin invalide.")?;
    if f <= d {
        return Err("La fin doit être après le début.".into());
    }
    Ok(CreneauPropose {
        debut: paris_vers_utc(j.and_time(d)),
        fin: paris_vers_utc(j.and_time(f)),
    })
}

/// Les créneaux saisis (lignes entièrement vides ignorées), de 1 à 5.
pub fn composer_creneaux(lignes: &[(String, String, String)]) -> Result<ProposerCreneaux, String> {
    let mut v = Vec::new();
    for (j, d, f) in lignes {
        if j.trim().is_empty() && d.trim().is_empty() && f.trim().is_empty() {
            continue;
        }
        v.push(composer_creneau(j, d, f)?);
    }
    if v.is_empty() {
        return Err("Proposez au moins un créneau.".into());
    }
    if v.len() > 5 {
        return Err("Cinq créneaux au plus.".into());
    }
    let mut dates: Vec<DateTime<Utc>> = v.iter().map(|c| c.debut).collect();
    dates.sort();
    dates.dedup();
    if dates.len() != v.len() {
        return Err("Deux créneaux commencent à la même heure.".into());
    }
    Ok(ProposerCreneaux {
        creneaux: v,
        modalite: None,
        salle_id: None,
        lieu_texte: None,
    })
}

#[component]
pub fn PageMesRendezVous() -> impl IntoView {
    let rechargement = RwSignal::new(0u32);
    let recharger = Callback::new(move |_| rechargement.update(|n| *n += 1));
    let ecriture = Ecriture::nouveau(recharger);
    let moteur = use_droits_moteur();
    let droits = use_droits();
    let donnees: LocalResource<Result<Vec<RdvVue>, ApiError>> = LocalResource::new(move || {
        let _ = rechargement.get();
        async move { session::client().agenda_rdv_miens().await.map(trier_rdv) }
    });
    view! {
        <Title text="Mes rendez-vous"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Mes rendez-vous".to_string()
            sous_titre="Rendez-vous avec les professeurs et les services : choisissez un créneau, annulez, ou proposez vos disponibilités.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Show when=move || moteur.with(|d| d.a("agenda.rdv.proposer"))>
            <ProposerUnRendezVous ecriture=ecriture/>
        </Show>
        <Show when=move || droits.get().portail_famille>
            <DemanderUnRendezVous ecriture=ecriture/>
            <ReserverEnCampagne ecriture=ecriture/>
        </Show>
        <Show when=move || !droits.get().portail_famille>
            <MaSoiree/>
        </Show>
        <h2>"Mes rendez-vous"</h2>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des rendez-vous…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun rendez-vous".to_string() message="Vos rendez-vous et vos demandes apparaîtront ici.".to_string()/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="agd-rdv-liste">
                    {l.into_iter().map(|r| view! { <CarteRdv rdv=r ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteRdv(rdv: RdvVue, ecriture: Ecriture) -> impl IntoView {
    let id = rdv.id;
    let motif = RwSignal::new(String::new());
    let lignes: Vec<(RwSignal<String>, RwSignal<String>, RwSignal<String>)> = (0..3)
        .map(|_| {
            (
                RwSignal::new(String::new()),
                RwSignal::new(String::new()),
                RwSignal::new(String::new()),
            )
        })
        .collect();
    let lignes = StoredValue::new(lignes);
    let erreur = RwSignal::new(None::<String>);
    let titre = format!(
        "{} · {}",
        libelle_nature_rdv(&rdv.nature),
        rdv.eleve_nom.clone().unwrap_or_default()
    );
    let qui = rdv.hote_nom.clone().map(|n| format!("Avec {n}"));
    let lieu = rdv
        .salle_libelle
        .clone()
        .or_else(|| rdv.lieu_texte.clone())
        .map(|l| format!(" · {l}"))
        .unwrap_or_default();
    let motif_aff = libelle_motif_rdv(&rdv.motif_categorie);
    let modalite = libelle_modalite_rdv(&rdv.modalite);
    let horaire = horaire_rdv(&rdv);
    let choix = attend_mon_choix(&rdv).then(|| rdv.propositions.clone());
    let creneaux_hote = attend_mes_creneaux(&rdv);
    let a_venir = est_a_venir(&rdv);
    // Le serveur n'ouvre la salle qu'à un rendez-vous confirmé, aux personnes qui y participent.
    let visio =
        rdv.modalite == "visio" && rdv.statut == "confirme" && a_venir && !rdv.informe_seulement;
    let hote = rdv.je_suis_hote;
    let passe_a_marquer = hote && a_venir;
    // Le serveur ne laisse refuser que la demande reçue par l'hôte ; le reste s'annule.
    let refus = peut_refuser(&rdv);
    let clos = matches!(
        rdv.statut.as_str(),
        "annule" | "refuse" | "honore" | "non_venu"
    );
    let motif_fait = rdv.motif_dernier_fait.clone();
    view! {
        <li class="agd-rdv">
            <strong>{titre}</strong>
            <Badge ton=ton_statut_rdv(&rdv.statut) libelle=libelle_statut_rdv(&rdv.statut)/>
            {rdv.restreint.then(|| view! { <Badge libelle="Confidentiel"/> })}
            {rdv.obligatoire.then(|| view! { <Badge ton=TonEtat::Info libelle="Convocation"/> })}
            <p>{qui}{format!(" · {motif_aff} · {modalite}{lieu}")}</p>
            {(!horaire.is_empty()).then(|| view! { <p>{horaire}</p> })}
            {visio.then(|| view! {
                <p>
                    <LienBouton href=page_salle(id) variante=Variante::Secondaire taille=Taille::Compacte>
                        "Entrer dans la salle de visio"
                    </LienBouton>
                </p>
            })}
            {motif_fait.map(|m| view! { <p>{format!("Motif : {m}")}</p> })}
            {rdv.informe_seulement.then(|| view! {
                <p>"Vous êtes informé de ce rendez-vous ; l'autre responsable ou l'élève y participe."</p>
            })}
            {choix.map(|props| view! {
                <ul class="agd-rdv-creneaux">
                    {props.into_iter().map(|p| {
                        let pid = p.id;
                        view! {
                            <li>
                                {date_heure_paris(p.debut)}
                                <Bouton
                                    variante=Variante::Primaire
                                    taille=Taille::Compacte
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client()
                                                .agenda_rdv_choisir(id, &ChoixCreneau { proposition_id: pid })
                                                .await?;
                                            Ok("Rendez-vous confirmé.".to_string())
                                        });
                                    })
                                >
                                    "Choisir ce créneau"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {creneaux_hote.then(|| view! {
                <form
                    class="agd-rdv-propose"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        let saisies: Vec<(String, String, String)> = lignes.with_value(|l| {
                            l.iter().map(|(j, d, f)| (j.get_untracked(), d.get_untracked(), f.get_untracked())).collect()
                        });
                        match composer_creneaux(&saisies) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(p) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().agenda_rdv_creneaux(id, &p).await?;
                                    Ok("Créneaux proposés.".to_string())
                                });
                            }
                        }
                    }
                >
                    <p>"Proposez jusqu'à trois créneaux (heures de Paris)."</p>
                    {lignes.with_value(|l| l.clone()).into_iter().enumerate().map(|(i, (j, d, f))| view! {
                        <ChampTexte id=format!("rdv-{id}-j{i}") libelle="Jour" genre="date" valeur=j/>
                        <ChampTexte id=format!("rdv-{id}-d{i}") libelle="De" genre="time" valeur=d/>
                        <ChampTexte id=format!("rdv-{id}-f{i}") libelle="À" genre="time" valeur=f/>
                    }).collect_view()}
                    {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Proposer ces créneaux"</Bouton>
                </form>
            })}
            {passe_a_marquer.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().agenda_rdv_marquer(id, &MarquerRdv { issue: "honore".into() }).await?;
                            Ok("Rendez-vous marqué comme tenu.".to_string())
                        });
                    })>"Marquer comme tenu"</Bouton>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().agenda_rdv_marquer(id, &MarquerRdv { issue: "non_venu".into() }).await?;
                            Ok("Absence signalée.".to_string())
                        });
                    })>"Personne n'est venu"</Bouton>
            })}
            {hote.then(|| view! { <super::rdv_fiche::FicheDeLHote id=id ecriture=ecriture/> })}
            {(!clos).then(|| view! {
                <ChampTexte id=format!("rdv-{id}-motif") libelle="Motif" valeur=motif/>
                {(a_venir && !hote).then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                session::client().agenda_rdv_empechement(id, &MotifRdv { motif: m }).await?;
                                Ok("L'hôte est prévenu : de nouveaux créneaux vous seront proposés.".to_string())
                            });
                        })>"Je ne peux plus"</Bouton>
                })}
                {(!rdv.informe_seulement).then(|| view! {
                    <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                if refus {
                                    session::client().agenda_rdv_refuser(id, &MotifRdv { motif: m }).await?;
                                    Ok("Demande refusée.".to_string())
                                } else {
                                    session::client().agenda_rdv_annuler(id, &MotifRdv { motif: m }).await?;
                                    Ok("Rendez-vous annulé.".to_string())
                                }
                            });
                        })>
                        {if refus { "Refuser la demande" } else { "Annuler le rendez-vous" }}
                    </Bouton>
                })}
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn rdv(statut: &str, hote: bool) -> RdvVue {
        RdvVue {
            id: Uuid::nil(),
            eleve_id: None,
            eleve_nom: None,
            nature: "scolaire".into(),
            restreint: false,
            hote_user_id: Uuid::nil(),
            hote_nom: None,
            statut: statut.into(),
            initiative: "personnel".into(),
            motif_categorie: "resultats".into(),
            motif_detail: None,
            modalite: "sur_place".into(),
            salle_libelle: None,
            lieu_texte: None,
            debut: None,
            fin: None,
            obligatoire: false,
            propositions: vec![],
            participants: vec![],
            je_suis_hote: hote,
            informe_seulement: false,
            motif_dernier_fait: None,
        }
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_statut_rdv("confirme"), "Confirmé");
        assert_eq!(ton_statut_rdv("annule"), TonEtat::Mal);
        assert_eq!(libelle_nature_rdv("inconnue"), "Rendez-vous");
    }

    #[test]
    fn actions_selon_la_place() {
        let mut r = rdv("propose", false);
        assert!(!attend_mon_choix(&r), "sans créneau rien à choisir");
        r.propositions.push(ent_types::agenda::PropositionVue {
            id: Uuid::nil(),
            debut: Utc::now(),
            fin: Utc::now(),
        });
        assert!(attend_mon_choix(&r));
        r.informe_seulement = true;
        assert!(!attend_mon_choix(&r) && !est_a_venir(&r));
        assert!(attend_mes_creneaux(&rdv("demande", true)));
        assert!(!attend_mes_creneaux(&rdv("demande", false)));
    }

    #[test]
    fn seul_l_hote_refuse_une_demande() {
        assert!(peut_refuser(&rdv("demande", true)));
        assert!(!peut_refuser(&rdv("demande", false)));
        assert!(!peut_refuser(&rdv("propose", true)));
    }

    #[test]
    fn horaire_cache_pour_un_informe() {
        let mut r = rdv("confirme", false);
        r.debut = Some(Utc::now());
        assert!(!horaire_rdv(&r).is_empty());
        r.informe_seulement = true;
        assert!(horaire_rdv(&r).is_empty());
    }

    #[test]
    fn tri_met_les_actions_d_abord() {
        let l = trier_rdv(vec![rdv("annule", false), rdv("demande", true)]);
        assert_eq!(l[0].statut, "demande");
    }

    #[test]
    fn creneaux_valides_et_erreurs() {
        assert!(composer_creneau("2026-12-14", "14:00", "14:30").is_ok());
        assert!(composer_creneau("", "14:00", "14:30").is_err());
        assert!(composer_creneau("2026-12-14", "15:00", "14:30").is_err());
        let vide = vec![(String::new(), String::new(), String::new())];
        assert!(composer_creneaux(&vide).is_err());
        let deux = vec![
            (
                "2026-12-14".to_string(),
                "14:00".to_string(),
                "14:30".to_string(),
            ),
            (
                "2026-12-14".to_string(),
                "14:00".to_string(),
                "15:00".to_string(),
            ),
        ];
        assert!(composer_creneaux(&deux).is_err());
        let ok = vec![
            (
                "2026-12-14".to_string(),
                "14:00".to_string(),
                "14:30".to_string(),
            ),
            (String::new(), String::new(), String::new()),
        ];
        assert_eq!(composer_creneaux(&ok).unwrap().creneaux.len(), 1);
    }
}
