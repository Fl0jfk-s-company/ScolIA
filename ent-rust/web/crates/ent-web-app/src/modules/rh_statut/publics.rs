//! `/web/rh/suivis-publics` (RH25) : contrats de l'EPLE (AED, AESH, PEC, vacataires), caps de six ans, affectations des
//! AESH aux élèves (heures seulement, aucune donnée médicale).

use std::collections::HashMap;

use ent_types::paie_rh::SuiviPublicDto;
use ent_web_api::FiltreListeEleves;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::*;
use super::{
    date_saisie, exporter, nom_de, noms_engagements, options_agents, options_engagements, refuser,
    Page,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageSuivisPublics() -> impl IntoView {
    view! {
        <Page titre="Contrats publics" sous_titre="AED, AESH, PEC et vacataires de l'établissement." actions={&["rh.public.gerer", "rh.dossier.lire", "rh.dossier.gerer"]}>
            <Contenu/>
        </Page>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = Memo::new(move |_| moteur.get().a("rh.public.gerer"));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    // Un lecteur de dossiers seul n'a pas la liste nommée : l'écran le montre sans les noms.
    let engagements = LocalResource::new(|| async {
        session::client()
            .rhs_engagements()
            .await
            .unwrap_or_default()
    });
    let suivis = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_suivis_publics().await }
    });
    let proches = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_caps_proches(180).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || {
            let Some(eng) = engagements.get() else {
                return view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any();
            };
            let noms = StoredValue::new(noms_engagements(&eng));
            let eng = StoredValue::new(eng);
            view! {
                <section class="rhe-section" aria-labelledby="sp-caps">
                    <h2 id="sp-caps" class="vs-section-titre">"CDI à proposer (cap de six ans sous 180 jours)"</h2>
                    {move || match proches.get() {
                        None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| proches.refetch())/> }.into_any(),
                        Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune échéance proche."</p> }.into_any(),
                        Some(Ok(l)) => view! {
                            <ul class="rhe-liste">
                                {l.into_iter().map(|s| view! {
                                    <li class="rhe-ligne">
                                        <strong>{noms.with_value(|n| nom_de(n, s.engagement_id))}</strong>
                                        <span>{s.cap_legal_le.map(|d| format!("Cap le {}", date(d)))}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                    }}
                </section>
                <section class="rhe-section" aria-labelledby="sp-suivis">
                    <h2 id="sp-suivis" class="vs-section-titre">"Suivis"</h2>
                    {move || match suivis.get() {
                        None => view! { <Squelette lignes=3 libelle="Chargement des suivis…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivis.refetch())/> }.into_any(),
                        Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun suivi déclaré"/> }.into_any(),
                        Some(Ok(l)) => vue_suivis(l, noms, ouvert, ecriture).into_any(),
                    }}
                </section>
                {move || {
                    let s = suivis.get().and_then(Result::ok).and_then(|l| l.into_iter().find(|s| Some(s.id) == ouvert.get()));
                    s.map(|s| view! { <Detail s=s noms=noms gerer=gerer ecriture=ecriture version=version/> })
                }}
                {move || gerer.get().then(|| view! { <Declaration eng=eng.get_value() ecriture=ecriture/> })}
            }.into_any()
        }}
    }
}

fn vue_suivis(
    l: Vec<SuiviPublicDto>,
    noms: StoredValue<HashMap<Uuid, String>>,
    ouvert: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let lignes: Vec<Vec<String>> = l
        .iter()
        .map(|s| {
            vec![
                noms.with_value(|n| nom_de(n, s.engagement_id)),
                libelle(&CADRES, &s.cadre),
                date(s.debut_cumul_le),
                s.cap_legal_le.map(date).unwrap_or_default(),
                s.cdi_propose_le.map(date).unwrap_or_default(),
            ]
        })
        .collect();
    let contenu = csv(
        &[
            "Agent",
            "Cadre",
            "Début du cumul",
            "Cap légal",
            "CDI proposé",
        ],
        &lignes,
    );
    view! {
        <ul class="rhe-liste">
            {l.into_iter().zip(lignes).map(|(s, t)| {
                let id = s.id;
                view! {
                    <li class="rhe-ligne">
                        <strong>{t[0].clone()}</strong>
                        <Badge libelle=t[1].clone() ton=TonEtat::Info/>
                        <span>{format!("Cumul depuis le {}", t[2])}</span>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, "rh-contrats-publics.csv", &contenu))>"Exporter (CSV)"</Bouton>
    }
}

#[component]
fn Detail(
    s: SuiviPublicDto,
    noms: StoredValue<HashMap<Uuid, String>>,
    gerer: Memo<bool>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = s.id;
    let aesh = s.cadre == "aesh";
    let le = RwSignal::new(aujourdhui().to_string());
    let dater = move |champ: &'static str| {
        let Some(d) = date_saisie(le) else {
            return refuser(ecriture, "Indiquez la date.");
        };
        ecriture.lancer(async move {
            session::client().rhs_dater_suivi(id, champ, d).await?;
            Ok("Suivi mis à jour.".to_string())
        });
    };
    let faits = [
        (
            "Autorisation du CA",
            s.autorisation_ca_le.map(|d| {
                format!(
                    "{} du {}",
                    s.autorisation_ca_ref.clone().unwrap_or_default(),
                    date(d)
                )
            }),
        ),
        (
            "Procès-verbal d'installation",
            s.pv_installation_le.map(date),
        ),
        ("Bilan de sortie", s.bilan_sortie_le.map(date)),
        ("CDI proposé", s.cdi_propose_le.map(date)),
        ("Cap légal", s.cap_legal_le.map(date)),
        (
            "Heures annuelles de référence",
            Some(s.heures_annuelles_ref.to_string()),
        ),
    ];
    view! {
        <section class="rhe-section" aria-labelledby="sp-detail">
            <h2 id="sp-detail" class="vs-section-titre">{noms.with_value(|n| nom_de(n, s.engagement_id))}</h2>
            <ul class="rhe-liste">
                {faits.into_iter().map(|(l, v)| view! {
                    <li class="rhe-ligne"><strong>{l}</strong><span>{v.unwrap_or_else(|| "Non renseigné".to_string())}</span></li>
                }).collect_view()}
            </ul>
            {move || gerer.get().then(|| view! {
                <div class="rhe-actions">
                    <ChampTexte id="sp-le" libelle="Date" genre="date" valeur=le/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| dater("pv_installation_le"))>"PV d'installation"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| dater("bilan_sortie_le"))>"Bilan de sortie"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| dater("cdi_propose_le"))>"CDI proposé"</Bouton>
                </div>
            })}
            {aesh.then(|| view! { <Accompagnes suivi=id gerer=gerer ecriture=ecriture version=version/> })}
        </section>
    }
}

#[component]
fn Accompagnes(
    suivi: Uuid,
    gerer: Memo<bool>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let affectations = LocalResource::new(move || {
        let _ = version.get();
        let g = gerer.get();
        async move {
            let c = session::client();
            let l = c.rhs_aesh_eleves(suivi).await?;
            // Les noms exigent `rh.public.gerer`.
            let noms: HashMap<Uuid, String> = if g {
                c.rhs_aesh_noms(suivi)
                    .await?
                    .into_iter()
                    .map(|e| (e.eleve_id, e.nom))
                    .collect()
            } else {
                HashMap::new()
            };
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    let recherche = RwSignal::new(String::new());
    let demande = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let nb_heures = RwSignal::new(String::new());
    let trouves = LocalResource::new(move || {
        let q = demande.get();
        async move {
            if q.len() < 2 {
                return None;
            }
            let f = FiltreListeEleves {
                q,
                statut: "actif".to_string(),
                limite: 20,
                ..Default::default()
            };
            Some(session::client().eleves_liste(&f).await)
        }
    });
    let envoyer = move || {
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'élève.");
        };
        let Some(d) = date_saisie(du) else {
            return refuser(ecriture, "Indiquez la date de début.");
        };
        let fin = au.get_untracked();
        let fin_lue = lire_date(&fin);
        if !fin.is_empty() && fin_lue.is_none() {
            return refuser(ecriture, "Date de fin invalide.");
        }
        let Some(minutes) = lire_centiemes(&nb_heures.get_untracked())
            .and_then(|c| i32::try_from(c * 60 / 100).ok())
        else {
            return refuser(ecriture, "Indiquez les heures par semaine (ex. 12,5).");
        };
        ecriture.lancer(async move {
            session::client()
                .rhs_affecter_aesh(suivi, e, d, fin_lue, minutes)
                .await?;
            Ok("Accompagnement enregistré.".to_string())
        });
    };
    view! {
        <h3>"Élèves accompagnés"</h3>
        {move || match affectations.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| affectations.refetch())/> }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève affecté."</p> }.into_any(),
            Some(Ok((l, noms))) => view! {
                <ul class="rhe-liste">
                    {l.into_iter().map(|a| view! {
                        <li class="rhe-ligne">
                            <strong>{noms.get(&a.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string())}</strong>
                            <span>{periode(a.du, a.au)}</span>
                            <span>{format!("{} h {:02} par semaine", a.heures_hebdo_minutes / 60, a.heures_hebdo_minutes % 60)}</span>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || gerer.get().then(|| view! {
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); demande.set(recherche.get_untracked().trim().to_string()); }>
                <ChampTexte id="ae-recherche" libelle="Chercher un élève" genre="search" valeur=recherche/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Chercher"</Bouton>
            </form>
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                {move || match trouves.get().flatten() {
                    None => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un élève".to_string()))
                            .chain(l.eleves.into_iter().map(|e| (e.id.to_string(), format!("{} {} ({})", e.prenom, e.nom, e.classe.unwrap_or_default()))))
                            .collect();
                        view! { <Selection id="ae-eleve" libelle="Élève" valeur=eleve options=choix/> }.into_any()
                    }
                }}
                <div class="rhe-grille">
                    <ChampTexte id="ae-du" libelle="Du" genre="date" valeur=du/>
                    <ChampTexte id="ae-au" libelle="Au (facultatif)" genre="date" valeur=au/>
                    <ChampTexte id="ae-heures" libelle="Heures par semaine" valeur=nb_heures/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Affecter"</Bouton>
            </form>
        })}
    }
}

#[component]
fn Declaration(
    eng: Vec<ent_types::paie_rh_listes::EngagementNommeDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let engagement = RwSignal::new(String::new());
    let cadre = RwSignal::new("aed".to_string());
    let debut = RwSignal::new(aujourdhui().to_string());
    let anterieurs = RwSignal::new("0".to_string());
    let ca_ref = RwSignal::new(String::new());
    let ca_le = RwSignal::new(String::new());
    let tuteur = RwSignal::new(String::new());
    let publics: Vec<_> = eng
        .iter()
        .filter(|e| {
            matches!(
                e.nature.as_str(),
                "aed" | "aesh" | "vacataire" | "intervenant" | "contractuel"
            )
        })
        .cloned()
        .collect();
    let envoyer = move || {
        let Ok(en) = engagement.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'engagement.");
        };
        let Some(d) = date_saisie(debut) else {
            return refuser(ecriture, "Indiquez le début du cumul.");
        };
        let Some(jours) = anterieurs
            .get_untracked()
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|j| *j >= 0)
        else {
            return refuser(ecriture, "Services antérieurs : un nombre de jours.");
        };
        let r = ca_ref.get_untracked().trim().to_string();
        let l = date_saisie(ca_le);
        if r.is_empty() != l.is_none() {
            return refuser(
                ecriture,
                "Délibération du CA : la référence et la date vont ensemble.",
            );
        }
        let c = cadre.get_untracked();
        let t = tuteur.get_untracked().parse::<Uuid>().ok();
        ecriture.lancer(async move {
            let ca = l.map(|l| (r.as_str(), l));
            session::client()
                .rhs_declarer_suivi(en, &c, d, jours, ca, t)
                .await?;
            Ok("Suivi déclaré.".to_string())
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="sp-nouveau">
            <h2 id="sp-nouveau" class="vs-section-titre">"Déclarer un suivi"</h2>
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <div class="rhe-grille">
                    <Selection id="sn-engagement" libelle="Engagement" valeur=engagement options={options_engagements(&publics)}/>
                    <Selection id="sn-cadre" libelle="Cadre" valeur=cadre options={options(&CADRES)}/>
                    <ChampTexte id="sn-debut" libelle="Premier recrutement" genre="date" valeur=debut/>
                    <ChampTexte id="sn-anterieurs" libelle="Services antérieurs (jours)" genre="number" valeur=anterieurs/>
                    <ChampTexte id="sn-ca-ref" libelle="Délibération du CA (exigée : AED, PEC)" valeur=ca_ref/>
                    <ChampTexte id="sn-ca-le" libelle="Date de la délibération" genre="date" valeur=ca_le/>
                    <Selection id="sn-tuteur" libelle="Tuteur (facultatif)" valeur=tuteur options={options_agents(&eng)}/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Déclarer"</Bouton>
            </form>
        </section>
    }
}
