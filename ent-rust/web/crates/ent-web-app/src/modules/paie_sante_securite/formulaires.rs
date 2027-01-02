//! Formulaires de la santé et sécurité au travail (RH7) : visites et avis, accidents, DUERP et actions, aménagements,
//! équipements. **Aucune donnée médicale** : un avis est un code, un aménagement est fonctionnel. Le serveur décide.

use ent_types::paie_rh7::SalarieChoixDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    libelle_etat_action, libelle_salarie, lire_date, lire_date_option, phrase_date,
};
use crate::modules::paie_contrats::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn options(liste: &[SalarieChoixDto]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|s| {
            (
                s.id.to_string(),
                libelle_salarie(&s.matricule, s.nom.as_deref()),
            )
        })
        .collect()
}

fn premier(liste: &[SalarieChoixDto]) -> String {
    liste.first().map(|s| s.id.to_string()).unwrap_or_default()
}

fn salarie_choisi(v: &str) -> Result<Uuid, ApiError> {
    v.parse()
        .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))
}

fn codes(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[component]
pub fn FormVisite(liste: Vec<SalarieChoixDto>, ecriture: Ecriture) -> impl IntoView {
    let salarie = RwSignal::new(premier(&liste));
    let motif = RwSignal::new("embauche".to_string());
    let prevue = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let (s, m, p) = (
            salarie.get_untracked(),
            motif.get_untracked(),
            prevue.get_untracked(),
        );
        ecriture.lancer(async move {
            let s = salarie_choisi(&s)?;
            let p = lire_date_option(&p, "la date prévue").map_err(ApiError::Invalide)?;
            session::client().rh_demander_visite(s, &m, p).await?;
            Ok("Visite ajoutée à la liste à demander.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire" role="group" aria-label="Ajouter une visite">
            <strong>"Ajouter une visite"</strong>
            <Selection id="sst-v-salarie" libelle="Salarié" valeur=salarie options=options(&liste)/>
            <Selection id="sst-v-motif" libelle="Motif" valeur=motif options=codes(&[
                ("embauche", "Visite d'embauche"), ("periodique", "Visite périodique"), ("reprise", "Visite de reprise"),
                ("pre_reprise", "Visite de pré-reprise"), ("suivi_renforce", "Suivi renforcé"),
            ])/>
            <ChampTexte id="sst-v-date" libelle="Date prévue (facultative)" valeur=prevue genre="date"/>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Ajouter la visite"</Bouton>
        </div>
    }
}

/// Gestes d'une visite selon son état : envoyer la demande, saisir l'avis (un code), annuler.
#[component]
pub fn GestesVisite(id: Uuid, etat: String, ecriture: Ecriture) -> impl IntoView {
    let avis = RwSignal::new("apte".to_string());
    let le = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let ouverte = etat == "a_demander" || etat == "demandee";
    let a_demander = etat == "a_demander";
    let demandee = etat == "demandee";
    view! {
        {a_demander.then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().rh_visite_demandee(id, aujourdhui()).await?;
                    Ok("Demande envoyée au service de santé au travail.".to_string())
                });
            })>"Demande envoyée aujourd'hui"</Bouton>
        })}
        {demandee.then(|| view! {
            <ChampTexte id=format!("sst-avis-le-{id}") libelle="Visite réalisée le" valeur=le genre="date"/>
            <Selection id=format!("sst-avis-{id}") libelle="Avis d'aptitude" valeur=avis options=codes(&[
                ("apte", "Apte"), ("apte_amenagements", "Apte avec aménagements"), ("inapte", "Inapte"),
            ])/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (d, a) = (le.get_untracked(), avis.get_untracked());
                ecriture.lancer(async move {
                    let d = lire_date(&d, "la date de la visite").map_err(ApiError::Invalide)?;
                    session::client().rh_enregistrer_avis(id, d, &a).await?;
                    Ok("Avis enregistré.".to_string())
                });
            })>"Enregistrer l'avis (définitif)"</Bouton>
        })}
        {ouverte.then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().rh_annuler_visite(id).await?;
                    Ok("Visite annulée.".to_string())
                });
            })>"Annuler la visite"</Bouton>
        })}
    }
}

#[component]
pub fn FormAccident(liste: Vec<SalarieChoixDto>, ecriture: Ecriture) -> impl IntoView {
    let salarie = RwSignal::new(premier(&liste));
    let le = RwSignal::new(String::new());
    let lieu = RwSignal::new("etablissement".to_string());
    let benin = RwSignal::new(false);
    let arret = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let (s, d, l, b, a) = (
            salarie.get_untracked(),
            le.get_untracked(),
            lieu.get_untracked(),
            benin.get_untracked(),
            arret.get_untracked(),
        );
        ecriture.lancer(async move {
            let s = salarie_choisi(&s)?;
            let d = lire_date(&d, "la date de l'accident").map_err(ApiError::Invalide)?;
            session::client()
                .rh_declarer_accident(s, d, &l, b, a)
                .await?;
            Ok("Accident enregistré.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire" role="group" aria-label="Enregistrer un accident du travail">
            <strong>"Enregistrer un accident du travail"</strong>
            <p class="texte-attenue">"Le fait seulement : aucune description de la blessure."</p>
            <Selection id="sst-a-salarie" libelle="Salarié" valeur=salarie options=options(&liste)/>
            <ChampTexte id="sst-a-date" libelle="Survenu le" valeur=le genre="date"/>
            <Selection id="sst-a-lieu" libelle="Lieu" valeur=lieu options=codes(&[
                ("etablissement", "Dans l'établissement"), ("trajet", "Sur le trajet"), ("mission", "En mission"), ("autre", "Autre lieu"),
            ])/>
            <Case id="sst-a-benin" libelle="Accident bénin (registre)" coche=benin/>
            <Case id="sst-a-arret" libelle="Avec arrêt de travail (signalement DSN sous 5 jours)" coche=arret/>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer l'accident"</Bouton>
        </div>
    }
}

#[component]
pub fn FormDuerp(ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<PieceChoisie>);
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_piece_choisie(&input).await {
                Lecture::Aucun => piece.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    piece.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    piece.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let envoyer = Callback::new(move |_| {
        let d = date.get_untracked();
        let Some(f) = piece.get_untracked() else {
            erreur.set(Some(
                "Choisissez d'abord le fichier du document unique.".into(),
            ));
            return;
        };
        ecriture.lancer(async move {
            let d = lire_date(&d, "la date d'effet").map_err(ApiError::Invalide)?;
            let v = session::client()
                .rh_televerser_duerp(d, &f.nom, &f.mime, &f.octets)
                .await?;
            piece.set(None);
            if let Some(input) = champ.get_untracked() {
                input.set_value("");
            }
            Ok(format!(
                "Version {} du document unique enregistrée.",
                v.numero
            ))
        });
    });
    view! {
        <div class="rhe-formulaire" role="group" aria-label="Nouvelle version du document unique">
            <strong>"Nouvelle version du document unique"</strong>
            <ChampTexte id="sst-d-date" libelle="En vigueur à partir du" valeur=date genre="date"/>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="sst-d-fichier">"Fichier (PDF, 10 Mo au maximum)"</label>
                <input id="sst-d-fichier" class="ui-champ__controle" type="file" node_ref=champ on:change=choisir/>
            </div>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer la version"</Bouton>
        </div>
    }
}

/// Fichier d'une version et consultation du CSE.
#[component]
pub fn GestesDuerp(id: Uuid, consulte: bool, ecriture: Ecriture) -> impl IntoView {
    view! {
        <a href=ent_web_api::lien_fichier_duerp(id) download>"Télécharger le document"</a>
        {(!consulte).then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().rh_duerp_cse(id, aujourdhui()).await?;
                    Ok("Consultation du CSE enregistrée.".to_string())
                });
            })>"CSE consulté aujourd'hui"</Bouton>
        })}
    }
}

/// Plan d'actions de prévention d'une version.
#[component]
pub fn ActionsDuerp(
    version_duerp: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let actions = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_actions_prevention(version_duerp).await }
    });
    let libelle = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let (l, e) = (libelle.get_untracked(), echeance.get_untracked());
        ecriture.lancer(async move {
            let e = lire_date_option(&e, "l'échéance").map_err(ApiError::Invalide)?;
            session::client()
                .rh_ajouter_action(version_duerp, l.trim(), e)
                .await?;
            Ok("Action ajoutée au plan de prévention.".to_string())
        });
    });
    view! {
        <div class="rhe-actions-plan">
            <strong>"Plan de prévention"</strong>
            {move || match actions.get() {
                None => view! { <span class="texte-attenue">"Chargement…"</span> }.into_any(),
                Some(Err(_)) => view! { <span class="texte-attenue">"Actions indisponibles."</span> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <span class="texte-attenue">"Aucune action."</span> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            let ouverte = a.etat == "a_faire" || a.etat == "en_cours";
                            let a_faire = a.etat == "a_faire";
                            let changer = move |etat: &'static str| {
                                ecriture.lancer(async move {
                                    session::client().rh_etat_action(id, etat).await?;
                                    Ok("Action mise à jour.".to_string())
                                });
                            };
                            view! {
                                <li class="rhe-ligne">
                                    <span>{a.libelle}</span>
                                    <span class="texte-attenue">{libelle_etat_action(&a.etat)}</span>
                                    {a.echeance_le.map(|d| view! { <span class="texte-attenue">{format!("Pour le {}", phrase_date(d))}</span> })}
                                    {a_faire.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("en_cours"))>"Commencée"</Bouton>
                                    })}
                                    {ouverte.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("faite"))>"Faite"</Bouton>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| changer("abandonnee"))>"Abandonner"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id=format!("sst-act-{version_duerp}") libelle="Nouvelle action" valeur=libelle/>
            <ChampTexte id=format!("sst-act-le-{version_duerp}") libelle="Échéance (facultative)" valeur=echeance genre="date"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter l'action"</Bouton>
        </div>
    }
}

#[component]
pub fn FormAmenagement(liste: Vec<SalarieChoixDto>, ecriture: Ecriture) -> impl IntoView {
    let salarie = RwSignal::new(premier(&liste));
    let texte = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let (s, t, d, f) = (
            salarie.get_untracked(),
            texte.get_untracked(),
            du.get_untracked(),
            au.get_untracked(),
        );
        ecriture.lancer(async move {
            let s = salarie_choisi(&s)?;
            let d = lire_date(&d, "le début").map_err(ApiError::Invalide)?;
            let f = lire_date_option(&f, "la fin").map_err(ApiError::Invalide)?;
            session::client()
                .rh_decrire_amenagement(s, t.trim(), d, f)
                .await?;
            Ok("Aménagement enregistré.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire" role="group" aria-label="Décrire un aménagement de poste">
            <strong>"Décrire un aménagement de poste"</strong>
            <Selection id="sst-m-salarie" libelle="Salarié" valeur=salarie options=options(&liste)/>
            <ChampTexte id="sst-m-texte" libelle="Description fonctionnelle (jamais de cause médicale)" valeur=texte/>
            <ChampTexte id="sst-m-du" libelle="À partir du" valeur=du genre="date"/>
            <ChampTexte id="sst-m-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer l'aménagement"</Bouton>
        </div>
    }
}

/// Équipements de protection d'un salarié : remise et restitution.
#[component]
pub fn Equipements(
    liste: Vec<SalarieChoixDto>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let salarie = RwSignal::new(premier(&liste));
    let designation = RwSignal::new(String::new());
    let remis = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let epi = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move { session::client().rh_epi(salarie_choisi(&s)?).await }
    });
    let remettre = Callback::new(move |_| {
        let (s, d, l) = (
            salarie.get_untracked(),
            designation.get_untracked(),
            remis.get_untracked(),
        );
        ecriture.lancer(async move {
            let s = salarie_choisi(&s)?;
            let l = lire_date(&l, "la date de remise").map_err(ApiError::Invalide)?;
            session::client().rh_remettre_epi(s, d.trim(), l).await?;
            Ok("Remise enregistrée.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire" role="group" aria-label="Équipements de protection">
            <strong>"Équipements de protection"</strong>
            <Selection id="sst-e-salarie" libelle="Salarié" valeur=salarie options=options(&liste)/>
            {move || match epi.get() {
                None => view! { <span class="texte-attenue">"Chargement…"</span> }.into_any(),
                Some(Err(_)) => view! { <span class="texte-attenue">"Équipements indisponibles."</span> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <span class="texte-attenue">"Aucun équipement remis."</span> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            view! {
                                <li class="rhe-ligne">
                                    <span>{e.designation}</span>
                                    <span class="texte-attenue">{format!("Remis le {}", phrase_date(e.remis_le))}</span>
                                    {match e.restitue_le {
                                        Some(d) => view! { <span class="texte-attenue">{format!("Rendu le {}", phrase_date(d))}</span> }.into_any(),
                                        None => view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_restituer_epi(id, aujourdhui()).await?;
                                                    Ok("Restitution enregistrée.".to_string())
                                                });
                                            })>"Rendu aujourd'hui"</Bouton>
                                        }.into_any(),
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="sst-e-designation" libelle="Équipement" valeur=designation/>
            <ChampTexte id="sst-e-le" libelle="Remis le" valeur=remis genre="date"/>
            <Bouton en_cours=ecriture.en_cours on_click=remettre>"Enregistrer la remise"</Bouton>
        </div>
    }
}

/// Ligne d'un aménagement de poste : description fonctionnelle et période, jamais de cause.
pub fn phrase_amenagement(v: &serde_json::Value) -> String {
    let texte = |c: &str| v[c].as_str().unwrap_or_default();
    let jour = |c: &str| {
        texte(c)
            .parse::<chrono::NaiveDate>()
            .map(|d| d.format("%d/%m/%Y").to_string())
            .ok()
    };
    let depuis = jour("du").unwrap_or_default();
    let jusqu = jour("au").map_or_else(String::new, |d| format!(" au {d}"));
    format!(
        "{} (du {depuis}{jusqu})",
        texte("description_fonctionnelle")
    )
}

/// RHP-202 : les aménagements saisis se relisent, salarié par salarié.
#[component]
pub fn AmenagementsSalarie(liste: Vec<SalarieChoixDto>, version: RwSignal<u32>) -> impl IntoView {
    let salarie = RwSignal::new(premier(&liste));
    let en_vigueur = LocalResource::new(move || {
        let _ = version.get();
        let choisi = salarie_choisi(&salarie.get()).ok();
        async move {
            match choisi {
                Some(s) => session::client().rh_amenagements_salarie(s).await.ok(),
                None => None,
            }
        }
    });
    view! {
        <Selection id="sst-lire-salarie" libelle="Aménagements en vigueur de" valeur=salarie options=options(&liste)/>
        {move || en_vigueur.get().flatten().map(|l| if l.is_empty() {
            view! { <p class="texte-attenue">"Aucun aménagement en vigueur."</p> }.into_any()
        } else {
            let lignes = l.iter().map(phrase_amenagement).collect::<Vec<_>>();
            view! { <ul class="rhe-liste">{lignes.into_iter().map(|t| view! { <li class="rhe-ligne">{t}</li> }).collect_view()}</ul> }.into_any()
        })}
    }
}
