//! Contrats de l'EPLE : AED, AESH, PEC, vacataires (socle 49, lot RH25) : `/web/rh/contrats-publics`. Cap légal des six ans
//! et proposition de CDI, service annuel de 1 607 h, crédit de formation, bilan de sortie du PEC, élèves accompagnés par un AESH
//! (**sans donnée médicale**). Aucune paie ici. Le serveur reste l'autorité (droit `rh.public.gerer`).

mod declarations;
pub mod modele;

use ent_web_ui::{
    AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use declarations::{AffecterEleve, OuvrirSuivi};
use modele::{
    libelle_cadre, peut_noter_bilan, peut_proposer_cdi, phrase_aesh, phrase_autorisation,
    phrase_cap, phrase_service, ton_cap, CADRES,
};

const HORIZON_CAP_JOURS: u32 = 180;

#[component]
pub fn PageContratsPublics() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Contrats de l'EPLE"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Contrats de l'EPLE : AED, AESH, PEC".to_string()
            sous_titre="Le cap des six ans, la proposition de CDI, le service annuel et le suivi des accompagnants.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_contrats_publics_rh() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui suit les contrats de l'EPLE."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let cadre = RwSignal::new(String::new());
    let aesh = RwSignal::new(None::<(Uuid, String)>);
    let proches = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .rh_caps_proches(aujourdhui(), HORIZON_CAP_JOURS)
                .await
        }
    });
    let suivis = LocalResource::new(move || {
        let (_, c) = (version.get(), cadre.get());
        async move {
            session::client()
                .rh_suivis_publics((!c.is_empty()).then_some(c.as_str()))
                .await
        }
    });
    let mut options = vec![(String::new(), "Tous les cadres".to_string())];
    options.extend(CADRES.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <OuvrirSuivi ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="cp-proches">
            <h2 id="cp-proches" class="vs-section-titre">"Caps des six ans proches (six mois)"</h2>
            {move || match proches.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des caps proches…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| proches.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun cap proche" message="Aucun contrat n'atteint six ans dans les six mois."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|s| {
                            let au = aujourdhui();
                            let ton = ton_cap(s.cap_legal_le, au, s.cdi_propose_le, i64::from(HORIZON_CAP_JOURS));
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_cadre(&s.cadre)}</strong>
                                    <span>{phrase_cap(s.cap_legal_le, au, s.cdi_propose_le).unwrap_or_default()}</span>
                                    <Badge libelle=if s.cdi_propose_le.is_some() { "CDI proposé" } else { "À traiter" } ton=ton/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="cp-suivis">
            <h2 id="cp-suivis" class="vs-section-titre">"Suivi des contrats"</h2>
            <Selection id="cp-cadre" libelle="Cadre" valeur=cadre options=options/>
            {move || match suivis.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des suivis…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivis.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun suivi" message="Aucun contrat n'est suivi dans ce cadre."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            let au = aujourdhui();
                            let cdi = peut_proposer_cdi(&s);
                            let bilan = peut_noter_bilan(&s);
                            let est_aesh = s.cadre == "aesh";
                            let cap = phrase_cap(s.cap_legal_le, au, s.cdi_propose_le);
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_cadre(&s.cadre)}</strong>
                                    <span>{phrase_service(&s)}</span>
                                    <span class="texte-attenue">{phrase_autorisation(&s)}</span>
                                    {cap.map(|c| view! { <span>{c}</span> })}
                                    {s.bilan_sortie_le.map(|d| view! { <span>{format!("Bilan de sortie le {}", d.format("%d/%m/%Y"))}</span> })}
                                    {cdi.then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_maj_suivi_public(id, None, Some(aujourdhui())).await?;
                                                Ok("Proposition de CDI enregistrée à la date du jour.".to_string())
                                            });
                                        })>"Noter la proposition de CDI"</Bouton>
                                    })}
                                    {bilan.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_maj_suivi_public(id, Some(aujourdhui()), None).await?;
                                                Ok("Bilan de sortie enregistré à la date du jour.".to_string())
                                            });
                                        })>"Noter le bilan de sortie"</Bouton>
                                    })}
                                    {est_aesh.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                let l = session::client().rh_aesh_eleves(id).await?;
                                                let p = phrase_aesh(&l, aujourdhui());
                                                aesh.set(Some((id, p.clone())));
                                                Ok(p)
                                            });
                                        })>"Voir l'accompagnement"</Bouton>
                                    })}
                                    {move || aesh.get().filter(|(i, _)| *i == id).map(|(_, p)| view! { <span>{p}</span> })}
                                    {est_aesh.then(|| view! { <AffecterEleve suivi=id ecriture=ecriture/> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
