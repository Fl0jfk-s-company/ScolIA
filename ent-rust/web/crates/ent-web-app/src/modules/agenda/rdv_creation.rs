//! Prendre un rendez-vous (socle 19, AG4) : le personnel propose des créneaux à une famille (ou
//! enregistre un rendez-vous déjà convenu), la famille en demande un à un professeur ou à un
//! service pour son enfant. Droits, délais et interlocuteurs possibles sont décidés par le serveur.

use ent_types::agenda::{DemanderRdv, ProposerRdv};
use ent_web_ui::{Bouton, ChampTexte, Selection, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::rdv::composer_creneaux;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const MOTIFS: [&str; 7] = [
    "resultats",
    "comportement",
    "assiduite",
    "orientation",
    "organisation",
    "sante_logistique",
    "autre",
];

pub const MODALITES: [&str; 3] = ent_types::agenda::MODALITES_RDV;

fn options(codes: &[&str], libelle: fn(&str) -> &'static str) -> Vec<(String, String)> {
    codes
        .iter()
        .map(|c| (c.to_string(), libelle(c).to_string()))
        .collect()
}

/// Champ facultatif : vide devient absent.
pub fn facultatif(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Créneaux et précisions saisis par le personnel vers la demande envoyée au serveur.
#[allow(clippy::too_many_arguments)]
pub fn composer_proposition(
    eleve: Uuid,
    motif: &str,
    detail: &str,
    modalite: &str,
    lieu: &str,
    lignes: &[(String, String, String)],
    inviter_eleve: bool,
    obligatoire: bool,
    deja_convenu: bool,
) -> Result<ProposerRdv, String> {
    let creneaux = composer_creneaux(lignes)?.creneaux;
    if deja_convenu && creneaux.len() != 1 {
        return Err("Un rendez-vous déjà convenu a un seul créneau.".into());
    }
    Ok(ProposerRdv {
        eleve_id: eleve,
        nature: None,
        motif_categorie: motif.to_string(),
        motif_detail: facultatif(detail),
        creneaux,
        modalite: Some(modalite.to_string()),
        salle_id: None,
        lieu_texte: facultatif(lieu),
        inviter_eleve,
        obligatoire,
        deja_convenu,
    })
}

#[component]
fn Case(id: &'static str, libelle: &'static str, valeur: RwSignal<bool>) -> impl IntoView {
    view! {
        <label class="ui-case" for=id>
            <input type="checkbox" id=id prop:checked=move || valeur.get()
                on:change=move |ev| valeur.set(event_target_checked(&ev))/>
            " " {libelle}
        </label>
    }
}

/// Formulaire du personnel : on cherche l'élève, puis on propose un à trois créneaux.
#[component]
pub fn ProposerUnRendezVous(ecriture: Ecriture) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let resultats = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.chars().count() < 2 {
                return Ok(Vec::new());
            }
            let filtre = ent_web_api::FiltreListeEleves {
                q,
                limite: 8,
                ..Default::default()
            };
            session::client()
                .eleves_liste(&filtre)
                .await
                .map(|l| l.eleves)
        }
    });
    view! {
        <h2>"Proposer un rendez-vous à une famille"</h2>
        <ChampTexte id="rdv-eleve" libelle="Nom de l'élève" genre="search" valeur=saisie/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            choisi.set(None);
            recherche.set(saisie.get_untracked().trim().to_string());
        })>"Chercher l'élève"</Bouton>
        {move || match resultats.get() {
            None => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="ui-aide">{move || if recherche.get().is_empty() { "" } else { "Aucun élève trouvé." }}</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|e| {
                        let id = e.id;
                        let nom = format!("{} {}", e.prenom, e.nom);
                        let classe = e.classe.unwrap_or_default();
                        let libelle = format!("{nom} {classe}");
                        view! {
                            <li class="ui-liste__element">
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                    on_click=Callback::new(move |_| choisi.set(Some((id, nom.clone()))))>
                                    {libelle}
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || choisi.get().map(|(id, nom)| view! { <Proposition eleve=id nom=nom ecriture=ecriture/> })}
    }
}

#[component]
fn Proposition(eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("resultats".to_string());
    let detail = RwSignal::new(String::new());
    let modalite = RwSignal::new("sur_place".to_string());
    let lieu = RwSignal::new(String::new());
    let inviter = RwSignal::new(false);
    let obligatoire = RwSignal::new(false);
    let convenu = RwSignal::new(false);
    let lignes = StoredValue::new(
        (0..3)
            .map(|_| {
                (
                    RwSignal::new(String::new()),
                    RwSignal::new(String::new()),
                    RwSignal::new(String::new()),
                )
            })
            .collect::<Vec<_>>(),
    );
    let erreur = RwSignal::new(None::<String>);
    let moteur = use_droits_moteur();
    view! {
        <form class="agd-rdv-propose" on:submit=move |ev| {
            ev.prevent_default();
            let saisies: Vec<(String, String, String)> = lignes.with_value(|l| {
                l.iter().map(|(j, d, f)| (j.get_untracked(), d.get_untracked(), f.get_untracked())).collect()
            });
            match composer_proposition(
                eleve,
                &motif.get_untracked(),
                &detail.get_untracked(),
                &modalite.get_untracked(),
                &lieu.get_untracked(),
                &saisies,
                inviter.get_untracked(),
                obligatoire.get_untracked(),
                convenu.get_untracked(),
            ) {
                Err(m) => erreur.set(Some(m)),
                Ok(p) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().agenda_rdv_proposer(&p).await?;
                        // Formulaire vidé : un second clic n'envoie pas la même proposition.
                        lignes.with_value(|l| {
                            for (j, d, f) in l {
                                j.set(String::new());
                                d.set(String::new());
                                f.set(String::new());
                            }
                        });
                        detail.set(String::new());
                        Ok(if p.deja_convenu {
                            "Rendez-vous enregistré.".to_string()
                        } else {
                            "Créneaux envoyés à la famille.".to_string()
                        })
                    });
                }
            }
        }>
            <h3>{format!("Pour {nom}")}</h3>
            <Selection id="rdv-motif" libelle="Sujet" valeur=motif
                options=options(&MOTIFS, super::rdv::libelle_motif_rdv)/>
            <ChampTexte id="rdv-detail" libelle="Précision (facultatif)" valeur=detail/>
            <Selection id="rdv-modalite" libelle="Modalité" valeur=modalite
                options=options(&MODALITES, super::rdv::libelle_modalite_rdv)/>
            <ChampTexte id="rdv-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <p>"Un à trois créneaux (heures de Paris)."</p>
            {lignes.with_value(|l| l.clone()).into_iter().enumerate().map(|(i, (j, d, f))| view! {
                <ChampTexte id=format!("rdv-n-j{i}") libelle="Jour" genre="date" valeur=j/>
                <ChampTexte id=format!("rdv-n-d{i}") libelle="De" genre="time" valeur=d/>
                <ChampTexte id=format!("rdv-n-f{i}") libelle="À" genre="time" valeur=f/>
            }).collect_view()}
            <Case id="rdv-inviter" libelle="Inviter aussi l'élève" valeur=inviter/>
            <Show when=move || moteur.with(|d| d.a("agenda.rdv.convoquer"))>
                <Case id="rdv-obligatoire" libelle="Convocation obligatoire" valeur=obligatoire/>
            </Show>
            <Case id="rdv-convenu" libelle="Déjà convenu avec la famille" valeur=convenu/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Envoyer la proposition"
            </Bouton>
        </form>
    }
}

/// Formulaire de la famille : l'enfant, puis la personne à rencontrer et le sujet.
#[component]
pub fn DemanderUnRendezVous(ecriture: Ecriture) -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        <h2>"Demander un rendez-vous"</h2>
        {move || match enfants.get() {
            None => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="ui-aide">"Aucun enfant n'est rattaché à votre compte."</p>
            }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = l.iter()
                    .map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom)))
                    .collect();
                view! { <Demande enfants=options ecriture=ecriture/> }.into_any()
            }
        }}
    }
}

#[component]
fn Demande(enfants: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let enfant = RwSignal::new(enfants.first().map(|e| e.0.clone()).unwrap_or_default());
    let hote = RwSignal::new(String::new());
    let motif = RwSignal::new("resultats".to_string());
    let detail = RwSignal::new(String::new());
    let modalite = RwSignal::new("sur_place".to_string());
    let accessibilite = RwSignal::new(false);
    let interprete = RwSignal::new(false);
    let erreur = RwSignal::new(None::<&'static str>);
    // Changer d'enfant efface la personne choisie, qui n'est peut-être pas la sienne.
    Effect::new(move |_| {
        enfant.track();
        hote.set(String::new());
    });
    let hotes = LocalResource::new(move || {
        let id = Uuid::parse_str(&enfant.get()).ok();
        async move {
            match id {
                Some(id) => session::client().agenda_rdv_hotes(id).await,
                None => Ok(Vec::new()),
            }
        }
    });
    view! {
        <form class="agd-rdv-propose" on:submit=move |ev| {
            ev.prevent_default();
            let (Ok(e), Ok(h)) = (Uuid::parse_str(&enfant.get_untracked()), Uuid::parse_str(&hote.get_untracked())) else {
                return erreur.set(Some("Choisissez la personne à rencontrer."));
            };
            erreur.set(None);
            let d = DemanderRdv {
                eleve_id: e,
                hote_user_id: h,
                motif_categorie: motif.get_untracked(),
                motif_detail: facultatif(&detail.get_untracked()),
                modalite: Some(modalite.get_untracked()),
                accessibilite: accessibilite.get_untracked(),
                interprete: interprete.get_untracked(),
            };
            ecriture.lancer(async move {
                session::client().agenda_rdv_demander(&d).await?;
                hote.set(String::new());
                detail.set(String::new());
                Ok("Demande envoyée.".to_string())
            });
        }>
            <Selection id="rdv-dem-enfant" libelle="Enfant" valeur=enfant options=enfants/>
            {move || match hotes.get() {
                None => ().into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| hotes.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let mut choix = vec![(String::new(), "Choisissez…".to_string())];
                    choix.extend(l.into_iter().map(|h| {
                        (h.user_id.to_string(), format!("{} ({})", h.nom.unwrap_or_default(), libelle_role_hote(&h.role)))
                    }));
                    view! { <Selection id="rdv-dem-hote" libelle="Personne à rencontrer" valeur=hote options=choix/> }.into_any()
                }
            }}
            <Selection id="rdv-dem-motif" libelle="Sujet" valeur=motif
                options=options(&MOTIFS, super::rdv::libelle_motif_rdv)/>
            <ChampTexte id="rdv-dem-detail" libelle="Précision (facultatif)" valeur=detail/>
            <Selection id="rdv-dem-modalite" libelle="Modalité souhaitée" valeur=modalite
                options=options(&MODALITES, super::rdv::libelle_modalite_rdv)/>
            <Case id="rdv-dem-access" libelle="J'ai besoin d'un lieu accessible" valeur=accessibilite/>
            <Case id="rdv-dem-interprete" libelle="J'ai besoin d'un interprète" valeur=interprete/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Envoyer la demande"
            </Bouton>
        </form>
    }
}

pub fn libelle_role_hote(role: &str) -> &'static str {
    match role {
        "prof" => "professeur",
        "cpe" => "vie scolaire",
        "direction" => "direction",
        "administratif" => "secrétariat",
        "infirmerie" => "infirmerie",
        _ => "établissement",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(j: &str, d: &str, f: &str) -> (String, String, String) {
        (j.into(), d.into(), f.into())
    }

    #[test]
    fn chaque_modalite_du_serveur_a_son_libelle() {
        assert_eq!(MODALITES[0], "sur_place");
        for m in MODALITES {
            assert_ne!(
                crate::modules::agenda::rdv::libelle_modalite_rdv(m),
                "Modalité à préciser",
                "{m}"
            );
        }
    }

    #[test]
    fn un_rendez_vous_convenu_a_un_seul_creneau() {
        let deux = [
            ligne("2027-01-12", "14:00", "14:30"),
            ligne("2027-01-13", "14:00", "14:30"),
        ];
        let p = |convenu| {
            composer_proposition(
                Uuid::nil(),
                "resultats",
                " ",
                "visio",
                "",
                &deux,
                false,
                false,
                convenu,
            )
        };
        assert!(p(true).is_err());
        let p = p(false).unwrap();
        assert_eq!(
            (p.creneaux.len(), p.motif_detail, p.lieu_texte),
            (2, None, None)
        );
        assert_eq!(p.modalite.as_deref(), Some("visio"));
    }
}
