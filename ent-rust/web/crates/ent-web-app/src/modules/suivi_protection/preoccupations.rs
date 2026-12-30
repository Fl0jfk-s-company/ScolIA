//! Socle 36, lot SO3 : préoccupations entrantes.
//!
//! - `/web/suivi/preoccupations` (tout le personnel) : signaler une préoccupation sur un élève, puis voir **seulement** si elle a
//!   été transmise et prise en compte (jamais la suite, jamais l'orientation : R-SOC11). Les numéros d'urgence passent avant le formulaire.
//! - `/web/suivi/file` (destinataires) : la file, la lecture du texte (tracée), la prise en charge, l'orientation (décision humaine),
//!   les compléments. Rien n'est notifié automatiquement (R-SOC6). Le serveur décide de ce que chacun voit.

use std::collections::HashMap;

use ent_web_api::{DetailPreoccupationDto, LignePreoccupationDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    controle_orientation, libelle_cercle_destinataire, libelle_escalade, libelle_orientation,
    libelle_origine, options_cercle_destinataire, options_motif_sans_suite, options_orientation,
    options_origine, valider_preoccupation, CONSIGNES_ECOUTE,
};
use super::{DangerImmediat, GardePersonnel};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

pub(super) async fn libelles(ids: Vec<Uuid>) -> HashMap<Uuid, String> {
    if ids.is_empty() {
        return HashMap::new();
    }
    session::client()
        .messagerie_libelles_eleves(&ids)
        .await
        .map(|l| l.into_iter().map(|e| (e.id, e.label)).collect())
        .unwrap_or_default()
}

// ── Émetteur ───────────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PagePreoccupations() -> impl IntoView {
    view! {
        <Title text="Signaler une préoccupation"/>
        <GardePersonnel titre="Signaler une préoccupation" sous_titre="Un élève vous inquiète : transmettez ce que vous avez vu ou entendu.">
            <DangerImmediat/>
            <ContenuEmetteur/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuEmetteur() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let statuts = LocalResource::new(move || {
        version.get();
        async { session::client().preoccupations_mes_statuts().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="pre-guide-titre">
            <h2 id="pre-guide-titre">"Si un élève se confie"</h2>
            <ul>{CONSIGNES_ECOUTE.iter().map(|c| view! { <li>{*c}</li> }).collect_view()}</ul>
        </section>
        <FormulaireSignalement ecriture=ecriture/>
        <section aria-labelledby="pre-statuts-titre">
            <h2 id="pre-statuts-titre">"Mes transmissions"</h2>
            <p class="texte-attenue">"Vous voyez si votre signalement a été pris en compte. Les suites données restent confidentielles."</p>
            {move || match statuts.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| statuts.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien de transmis" message="Vous n'avez transmis aucune préoccupation."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|s| view! {
                            <li class="jvs-ligne">
                                <p>{format!("Transmise le {}", date_heure_paris(s.transmis_le))}</p>
                                {match s.prise_en_compte_le {
                                    Some(p) => view! { <Badge libelle="Prise en compte" ton=TonEtat::Ok/><span>{format!(" le {}", date_heure_paris(p))}</span> }.into_any(),
                                    None => view! { <Badge libelle="Transmise, pas encore prise en compte" ton=TonEtat::Avertissement/> }.into_any(),
                                }}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireSignalement(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let origine = RwSignal::new("direct".to_string());
    let cercle = RwSignal::new("protection".to_string());
    let danger = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let erreur_texte = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    // Venu d'un autre écran (appel, discipline…) : élève, origine et référence suivent ; jamais de texte par l'adresse.
    let requete = leptos_router::hooks::use_query_map();
    let parametre = move |nom: &str| requete.with_untracked(|q| q.get(nom));
    let origine_venue = parametre("origine");
    let reference = parametre("ref").and_then(|r| r.parse::<Uuid>().ok());
    let eleve_venu = parametre("eleve").and_then(|r| r.parse::<Uuid>().ok());
    let envoyee = RwSignal::new(None::<Uuid>);
    Effect::new(move |_| {
        if let Some(o) = origine_venue.clone() {
            origine.set(o);
        }
        if let Some(id) = eleve_venu {
            leptos::task::spawn_local(async move {
                let noms = libelles(vec![id]).await;
                let nom = noms
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| "Élève".to_string());
                eleve.set(Some((id, nom)));
            });
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, _)) = eleve.get_untracked() else {
            erreur.set(Some("Choisissez l'élève concerné.".to_string()));
            return;
        };
        let t = match valider_preoccupation(&texte.get_untracked()) {
            Ok(t) => t,
            Err(m) => {
                erreur_texte.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        erreur_texte.set(None);
        let (o, c, d) = (
            origine.get_untracked(),
            cercle.get_untracked(),
            danger.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client().preoccupation_signaler_ref(id, &o, reference, &c, d, &t).await.map(|a| {
                envoyee.set(Some(a.id));
                if a.personne_prevenue {
                    "Préoccupation transmise au service. Si l'élève est en danger immédiat, appelez le 17, le 15 ou le 119 : aucun avis envoyé par ScolIA ne remplace un appel.".to_string()
                } else {
                    "Préoccupation enregistrée. ScolIA n'a pu prévenir personne : appelez le 119.".to_string()
                }
            })
        });
        eleve.set(None);
        texte.set(String::new());
        danger.set(false);
    };
    view! {
        <section aria-labelledby="pre-form-titre">
            <h2 id="pre-form-titre">"Signaler"</h2>
            <form on:submit=soumettre novalidate=true>
                <Alerte niveau=Niveau::Avertissement titre="Si la personne en cause travaille dans l'établissement et peut faire partie de la cellule, n'utilisez pas ce formulaire : appelez le 119."/>
                {move || match eleve.get() {
                    Some((_, nom)) => view! {
                        <p>{format!("Élève : {nom} ")}
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer"</Bouton>
                        </p>
                    }.into_any(),
                    None => view! {
                        <RechercheEleve id="pre-eleve" libelle="Élève concerné" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <Selection id="pre-origine" libelle="D'où vient l'information ?" valeur=origine options=options_origine() requis=true/>
                <Selection id="pre-cercle" libelle="À qui l'adresser ?" valeur=cercle options=options_cercle_destinataire() requis=true/>
                <ZoneTexte id="pre-texte" libelle="Ce que vous avez vu ou entendu" valeur=texte requis=true erreur=erreur_texte
                    aide="Les faits, datés, et les mots exacts entre guillemets. Pas d'interprétation, pas de diagnostic."/>
                <Case id="pre-danger" libelle="Je crains un danger immédiat (j'ai déjà appelé ou je vais appeler le 17, le 15 ou le 119)" coche=danger/>
                <Show when=move || danger.get()>
                    <Alerte niveau=Niveau::Avertissement titre="Appelez maintenant le 17, le 15 ou le 119 : le destinataire peut recevoir un avis, qui ne remplace pas un appel."/>
                </Show>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Transmettre"</Bouton>
            </form>
            {move || envoyee.get().map(|id| view! { <super::complements::JoindreCapture id=id ecriture=ecriture/> })}
        </section>
    }
}

// ── Destinataire ───────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageFilePreoccupations() -> impl IntoView {
    view! {
        <Title text="Préoccupations reçues"/>
        <GardePersonnel titre="Préoccupations reçues" sous_titre="Ce qui vous est adressé : prendre en charge, puis orienter.">
            <DangerImmediat/>
            <ContenuFile/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuFile() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    let ouvertes = RwSignal::new(true);
    let file = LocalResource::new(move || {
        version.get();
        let o = ouvertes.get();
        async move {
            let l = session::client().preoccupations_file(o).await?;
            let noms = libelles(l.iter().map(|x| x.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Case id="file-ouvertes" libelle="Seulement celles qui attendent une orientation" coche=ouvertes/>
        {move || match file.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la file…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Rien en attente" message="Aucune préoccupation ne vous est adressée."/> }.into_any(),
            Some(Ok((l, noms))) => view! { <ListeFile lignes=l noms=noms ouvert=ouvert/> }.into_any(),
        }}
        {move || ouvert.get().map(|id| view! { <DetailPreoccupation id=id version=version ecriture=ecriture/> })}
    }
}

#[component]
fn ListeFile(
    lignes: Vec<LignePreoccupationDto>,
    noms: HashMap<Uuid, String>,
    ouvert: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {lignes.into_iter().map(|l| {
                let id = l.id;
                let nom = noms.get(&l.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                view! {
                    <li class="jvs-ligne">
                        <h3>{nom}</h3>
                        {l.danger_immediat.then(|| view! { <Badge libelle="Danger immédiat signalé" ton=TonEtat::Mal/> })}
                        {l.escalade.as_deref().map(|e| view! { <Badge libelle=libelle_escalade(e) ton=TonEtat::Avertissement/> })}
                        {match (&l.orientation_code, l.prise_le) {
                            (Some(o), _) => view! { <Badge libelle=libelle_orientation(o) ton=TonEtat::Ok/> }.into_any(),
                            (None, Some(_)) => view! { <Badge libelle="Prise en charge" ton=TonEtat::Info/> }.into_any(),
                            (None, None) => view! { <Badge libelle="À prendre" ton=TonEtat::Avertissement/> }.into_any(),
                        }}
                        <p>{format!("{} · {} · reçue le {}", libelle_origine(&l.origine), libelle_cercle_destinataire(&l.destinataire_cercle), date_heure_paris(l.le))}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn DetailPreoccupation(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        version.get();
        async move { session::client().preoccupation(id).await }
    });
    view! {
        <section aria-label="Détail de la préoccupation">
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Ouverture…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <CorpsPreoccupation detail=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CorpsPreoccupation(detail: DetailPreoccupationDto, ecriture: Ecriture) -> impl IntoView {
    let id = detail.ligne.id;
    let oriente = detail.ligne.orientation_code.is_some();
    let prise = detail.ligne.prise_le.is_some();
    let cellule =
        detail.ligne.destinataire_cercle == "protection" || detail.ligne.escalade.is_some();
    let orientation = RwSignal::new(if cellule {
        "ip".to_string()
    } else {
        "psy".to_string()
    });
    let motif = RwSignal::new("sans_objet".to_string());
    let complement = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3>"Texte transmis"</h3>
        <p class="texte-attenue">"L'ouverture de ce texte est consignée dans le journal d'accès."</p>
        <pre class="texte-protege">{detail.texte}</pre>
        <super::complements::CapturesJointes id=id/>
        {detail.complements.into_iter().map(|c| view! { <pre class="texte-protege">{c}</pre> }).collect_view()}
        {(!detail.regroupee_avec.is_empty()).then(|| view! { <p>{format!("Regroupée avec {} autre(s) préoccupation(s).", detail.regroupee_avec.len())}</p> })}
        {detail.dossier_id.map(|_| view! { <p>"Un dossier de protection est ouvert : voir « Protection de l'enfance »."</p> })}
        {(!prise && !oriente).then(|| view! {
            <Bouton on_click=Callback::new(move |_| {
                ecriture.lancer(async move { session::client().preoccupation_prendre(id).await.map(|()| "Prise en charge.".to_string()) });
            })>"Prendre en charge"</Bouton>
        })}
        {(!oriente).then(|| view! {
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let o = orientation.get_untracked();
                match controle_orientation(&o, &motif.get_untracked()) {
                    Ok(m) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().preoccupation_orienter(id, &o, m.as_deref()).await.map(|d| match d {
                                Some(_) => "Orientée : le dossier est ouvert, le texte repris en première version.".to_string(),
                                None => "Orientée.".to_string(),
                            })
                        });
                    }
                    Err(m) => erreur.set(Some(m)),
                }
            }>
                <h3>"Orienter"</h3>
                <p class="texte-attenue">"C'est une décision humaine : rien ne part sans vous."</p>
                <Selection id="pre-orientation" libelle="Suite à donner" valeur=orientation options=options_orientation(cellule) requis=true/>
                {move || (orientation.get() == "sans_suite").then(|| view! {
                    <Selection id="pre-motif" libelle="Motif" valeur=motif options=options_motif_sans_suite() requis=true/>
                })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Orienter"</Bouton>
            </form>
        })}
        <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            match valider_preoccupation(&complement.get_untracked()) {
                Ok(t) => {
                    complement.set(String::new());
                    ecriture.lancer(async move { session::client().preoccupation_completer(id, &t).await.map(|()| "Complément ajouté.".to_string()) });
                }
                Err(m) => erreur.set(Some(m)),
            }
        }>
            <ZoneTexte id="pre-complement" libelle="Ajouter un complément" valeur=complement/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
        </form>
    }
}
