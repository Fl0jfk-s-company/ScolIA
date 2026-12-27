//! Entretiens côté direction : planifier, rédiger la partie de l'employeur, constater la tenue, signer, annuler.

use ent_types::paie_rh::{EntretienDto, EntretienListeDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Bouton, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_etat_entretien, libelle_type, lire_date, phrase_date};
use super::Noms;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Entretiens(noms: Noms, options: Vec<(String, String)>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noms = StoredValue::new(noms);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_entretiens().await }
    });
    let ouvert = RwSignal::new(None::<Uuid>);
    let salarie = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let genre = RwSignal::new("parcours".to_string());
    let prevu = RwSignal::new(String::new());
    let reprise = RwSignal::new(String::new());
    let planifier = Callback::new(move |_| {
        let (s, g, p, r) = (
            salarie.get_untracked(),
            genre.get_untracked(),
            prevu.get_untracked(),
            reprise.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let p = lire_date(&p, "la date prévue").map_err(ApiError::Invalide)?;
            let r = if g == "retour_absence" {
                Some(lire_date(&r, "la date de reprise").map_err(ApiError::Invalide)?)
            } else {
                None
            };
            session::client()
                .rh_planifier_entretien(s, &g, p, r)
                .await?;
            Ok("Entretien planifié.".to_string())
        });
    });
    let types = ["parcours", "bilan_8_ans", "retour_absence", "annuel"]
        .iter()
        .map(|t| (t.to_string(), libelle_type(t).to_string()))
        .collect::<Vec<_>>();
    view! {
        <section class="rhe-section" aria-labelledby="ent-liste">
            <h2 id="ent-liste" class="vs-section-titre">"Entretiens planifiés et comptes rendus"</h2>
            <RetourEcriture ecriture=ecriture/>
            <div class="rhe-formulaire" role="group" aria-label="Planifier un entretien">
                <strong>"Planifier un entretien"</strong>
                <Selection id="ent-salarie" libelle="Salarié" valeur=salarie options=options/>
                <Selection id="ent-type" libelle="Type" valeur=genre options=types/>
                <ChampTexte id="ent-prevu" libelle="Prévu le" valeur=prevu genre="date"/>
                {move || (genre.get() == "retour_absence").then(|| view! {
                    <ChampTexte id="ent-reprise" libelle="Date de reprise" valeur=reprise genre="date"/>
                })}
                <Bouton en_cours=ecriture.en_cours on_click=planifier>"Planifier"</Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des entretiens…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun entretien" message="Aucun entretien n'est planifié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e: EntretienListeDto| {
                            let id = e.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_type(&e.type_entretien)}</strong>
                                    <span>{noms.with_value(|n| n.get(&e.salarie_id).cloned())}</span>
                                    <span>{format!("Prévu le {}", phrase_date(e.prevu_le))}</span>
                                    <span class="texte-attenue">{libelle_etat_entretien(&e.etat)}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) });
                                    })>"Compte rendu"</Bouton>
                                    {move || (ouvert.get() == Some(id)).then(|| view! { <Detail id=id version=version ecriture=ecriture/> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Detail(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_entretien(id).await }
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du compte rendu…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <Compte entretien=e ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Compte(entretien: EntretienDto, ecriture: Ecriture) -> impl IntoView {
    let id = entretien.id;
    let employeur = entretien.parties.iter().find(|p| p.partie == "employeur");
    let salarie = entretien.parties.iter().find(|p| p.partie == "salarie");
    let signee = employeur.is_some_and(|p| p.signee);
    let ecrite = employeur.is_some();
    let texte = RwSignal::new(employeur.map(|p| p.texte.clone()).unwrap_or_default());
    let partie_salarie = salarie.map(|p| {
        format!(
            "{}{}",
            p.texte,
            if p.signee {
                " (signée)"
            } else {
                " (non signée)"
            }
        )
    });
    let tenu_le = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let confirmer = RwSignal::new(false);
    let planifie = entretien.etat == "planifie";
    let tenu = entretien.etat == "tenu";
    let modifiable = (planifie || tenu) && !signee;
    let enregistrer = Callback::new(move |_| {
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rh_ecrire_partie(id, "employeur", t.trim())
                .await?;
            Ok("Partie de l'employeur enregistrée.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire">
            {if modifiable {
                view! {
                    <ZoneTexte id=format!("cr-emp-{id}") libelle="Partie de l'employeur" valeur=texte/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer le texte"</Bouton>
                }.into_any()
            } else {
                view! { <p><strong>"Employeur : "</strong>{texte.get_untracked()}{signee.then_some(" (signée)")}</p> }.into_any()
            }}
            <p><strong>"Salarié : "</strong>{partie_salarie.unwrap_or_else(|| "Pas encore rédigée.".to_string())}</p>
            {planifie.then(|| view! {
                <ChampTexte id=format!("cr-tenu-{id}") libelle="Entretien tenu le" valeur=tenu_le genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let d = tenu_le.get_untracked();
                    ecriture.lancer(async move {
                        let d = lire_date(&d, "la date de l'entretien").map_err(ApiError::Invalide)?;
                        session::client().rh_tenir_entretien(id, d).await?;
                        Ok("Entretien marqué tenu : le compte rendu peut être signé.".to_string())
                    });
                })>"Entretien tenu"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rh_annuler_entretien(id).await?;
                        Ok("Entretien annulé.".to_string())
                    });
                })>"Annuler l'entretien"</Bouton>
            })}
            {(tenu && ecrite && !signee).then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Signer la partie de l'employeur"</Bouton>
            })}
            <Confirmation
                ouvert=confirmer
                id=format!("cr-signer-{id}")
                titre="Signer le compte rendu ?"
                message="La partie signée ne se modifie plus. Le salarié pourra la lire."
                libelle_confirmer="Signer"
                libelle_annuler="Plus tard"
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rh_signer_partie(id, "employeur").await?;
                        Ok("Partie de l'employeur signée.".to_string())
                    });
                })
            />
        </div>
    }
}
