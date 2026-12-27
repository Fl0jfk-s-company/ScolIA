//! Mineurs en travaux réglementés et référents (socle 51, lot PBA10), affichés sur `/web/apprentissage`. Ateliers déclarés (les
//! inscriptions de mineurs y sont contrôlées par le serveur), dossier d'un jeune (avis, formation à la sécurité, encadrant,
//! conformité) et désignation d'un référent. Aucune donnée médicale : un avis d'aptitude n'est qu'une date.

use ent_web_api::{ApiError, AptitudeJeune, AtelierReglementeApi, DerogationTravaux};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Phrase de conformité d'un jeune pour un atelier.
pub fn texte_conformite(mineur: bool, manques: &[String]) -> String {
    match (mineur, manques.is_empty()) {
        (false, _) => "Majeur : pas de condition particulière.".to_string(),
        (true, true) => {
            "Mineur en règle : peut travailler sur les équipements réglementés.".to_string()
        }
        (true, false) => format!("Mineur : il manque {}.", manques.join(", ")),
    }
}

/// Valeur `groupe:<uuid>` ou `activite:<uuid>` d'une cible choisie.
pub fn cible_saisie(valeur: &str) -> Option<(Option<Uuid>, Option<Uuid>)> {
    let (nature, id) = valeur.split_once(':')?;
    let id = Uuid::parse_str(id).ok()?;
    match nature {
        "groupe" => Some((Some(id), None)),
        "activite" => Some((None, Some(id))),
        _ => None,
    }
}

fn derogations_en_cours(l: Vec<DerogationTravaux>) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir une dérogation…".to_string())];
    v.extend(l.into_iter().filter(|d| d.retiree_le.is_none()).map(|d| {
        (
            d.id.to_string(),
            format!("{} (échéance {})", d.lieu_libelle, d.echeance),
        )
    }));
    v
}

#[component]
pub fn AteliersReglementes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_ateliers().await });
    let derogations =
        LocalResource::new(|| async { session::client().apprentissage_derogations().await });
    let cibles =
        LocalResource::new(|| async { session::client().apprentissage_cibles_atelier().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let derogation = RwSignal::new(String::new());
    let cible = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = Uuid::parse_str(&derogation.get_untracked()) else {
            return erreur.set(Some(
                "Choisissez la dérogation qui couvre l'atelier.".to_string(),
            ));
        };
        let Some((g, a)) = cible_saisie(&cible.get_untracked()) else {
            return erreur.set(Some("Choisissez le groupe ou l'activité.".to_string()));
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .apprentissage_declarer_atelier(d, g, a)
                .await?;
            Ok(
                "Atelier déclaré : les inscriptions de mineurs y sont désormais contrôlées."
                    .to_string(),
            )
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-atel">
            <h2 id="ap-atel" class="vs-section-titre">"Ateliers à travaux réglementés"</h2>
            <p class="fgc-aide">"Un mineur ne peut être ajouté à un atelier déclaré qu'avec une dérogation valide, un avis d'aptitude, la formation à la sécurité et un encadrant."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux ateliers réglementés."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun atelier déclaré" message="Déclarez les groupes ou activités où des machines ou travaux réglementés sont utilisés."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <UnAtelier atelier=a ecriture=ecr/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Déclarer un atelier"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    {move || match derogations.get() {
                        Some(Ok(l)) => view! { <Selection id="at-d" libelle="Dérogation" valeur=derogation options=derogations_en_cours(l)/> }.into_any(),
                        _ => ().into_any(),
                    }}
                    {move || match cibles.get() {
                        Some(Ok(l)) => {
                            let mut options = vec![(String::new(), "Choisir un groupe ou une activité…".to_string())];
                            options.extend(l.into_iter().map(|c| {
                                let nature = if c.nature == "groupe" { "Groupe" } else { "Activité" };
                                (format!("{}:{}", c.nature, c.id), format!("{nature} : {}", c.libelle))
                            }));
                            view! { <Selection id="at-c" libelle="Groupe ou activité" valeur=cible options=options/> }.into_any()
                        }
                        _ => ().into_any(),
                    }}
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Déclarer l'atelier"</Bouton></div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn UnAtelier(atelier: AtelierReglementeApi, ecriture: Ecriture) -> impl IntoView {
    let id = atelier.id;
    let voir = RwSignal::new(false);
    let inscrits = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if v {
                Some(session::client().apprentissage_inscrits_atelier(id).await)
            } else {
                None
            }
        }
    });
    let nom = atelier.libelle.clone();
    view! {
        <article class="pile carte">
            <h3>{atelier.libelle}</h3>
            <p>"Dérogation : "{atelier.lieu_libelle}</p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Vérifier les inscrits de {nom}")
                    on_click=Callback::new(move |_| voir.set(true))>"Vérifier les inscrits"</Bouton>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("Retirer la déclaration de {nom}")
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().apprentissage_retirer_atelier(id).await?;
                            Ok("Déclaration retirée : les inscriptions ne sont plus contrôlées pour cet atelier.".to_string())
                        });
                    })>"Retirer la déclaration"</Bouton>
            </div>
            {move || inscrits.get().flatten().map(|r| match r {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| inscrits.refetch())/> }.into_any(),
                Ok(l) if l.is_empty() => view! { <p role="status">"Aucun élève inscrit."</p> }.into_any(),
                Ok(l) => view! {
                    <ul>{l.into_iter().map(|e| {
                        let ton = if e.manques.is_empty() { TonEtat::Ok } else { TonEtat::Mal };
                        let badge = if e.manques.is_empty() { "En règle" } else { "À régulariser" };
                        view! { <li>{e.prenom}" "{e.nom}" "<Badge libelle=badge ton=ton/>" "{texte_conformite(e.mineur, &e.manques)}</li> }
                    }).collect_view()}</ul>
                }.into_any(),
            })}
        </article>
    }
}

/// Recherche d'un agent de l'établissement (personne) pour un encadrant ou un référent.
#[component]
pub fn RecherchePersonneInterne(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    on_choisir: Callback<(Uuid, String)>,
) -> impl IntoView {
    let requete = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultats = RwSignal::new(None::<Vec<(Uuid, String)>>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = requete.get_untracked();
        if q.trim().chars().count() < 2 {
            return erreur.set(Some("Saisissez au moins 2 caractères.".to_string()));
        }
        erreur.set(None);
        spawn_local(async move {
            match session::client().apprentissage_personnes_internes(&q).await {
                Ok(l) => resultats.set(Some(
                    l.into_iter().map(|p| (p.personne_id, p.nom)).collect(),
                )),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <form role="search" on:submit=chercher novalidate=true>
            <ChampTexte id=id libelle=libelle valeur=requete genre="search" erreur=Signal::derive(move || erreur.get()) autocomplete="off"/>
            <Bouton soumettre=true>"Rechercher"</Bouton>
        </form>
        {move || resultats.get().map(|l| if l.is_empty() {
            view! { <p class="texte-attenue" role="status">"Aucun agent ne correspond."</p> }.into_any()
        } else {
            view! {
                <ul class="jvs-liste" aria-label="Agents trouvés">
                    {l.into_iter().map(|(pid, nom)| {
                        let choix = nom.clone();
                        view! { <li><Bouton variante=Variante::Secondaire libelle_accessible=format!("Choisir {nom}")
                            on_click=Callback::new(move |_| on_choisir.run((pid, choix.clone())))>{nom}</Bouton></li> }
                    }).collect_view()}
                </ul>
            }.into_any()
        })}
    }
}

#[component]
pub fn DossierJeune() -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let derogations =
        LocalResource::new(|| async { session::client().apprentissage_derogations().await });
    view! {
        <section class="fgc-section" aria-labelledby="ap-jeune">
            <h2 id="ap-jeune" class="vs-section-titre">"Dossier d'un jeune en atelier"</h2>
            <p class="fgc-aide">"Seules les dates de l'avis sont conservées : aucun diagnostic ni information médicale."</p>
            <RechercheEleve id="ap-jeune-r" libelle="Nom de l'élève" on_choisir=Callback::new(move |c| choisi.set(Some(c)))/>
            {move || choisi.get().map(|(eleve, nom)| match derogations.get() {
                Some(Ok(d)) => view! { <FicheJeune eleve=eleve nom=nom derogations=d/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| derogations.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            })}
        </section>
    }
}

#[component]
fn FicheJeune(eleve: Uuid, nom: String, derogations: Vec<DerogationTravaux>) -> impl IntoView {
    let avis = LocalResource::new(move || async move {
        session::client().apprentissage_aptitudes(eleve).await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| avis.refetch()));
    let derogation = RwSignal::new(String::new());
    let avis_le = RwSignal::new(aujourdhui().to_string());
    let jusqu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options = derogations_en_cours(derogations.clone());
    let lieux = StoredValue::new(derogations);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = Uuid::parse_str(&derogation.get_untracked()) else {
            return erreur.set(Some("Choisissez la dérogation.".to_string()));
        };
        let (a, j) = match (
            date_saisie(&avis_le.get_untracked()),
            date_saisie(&jusqu.get_untracked()),
        ) {
            (Ok(a), Ok(j)) => (a, j),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .apprentissage_enregistrer_aptitude(eleve, d, a, j)
                .await?;
            Ok("Avis enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <h3>{nom}</h3>
        {move || match avis.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux avis d'aptitude."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avis" message="Aucun avis d'aptitude n'est enregistré pour cet élève."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| {
                let lieu = lieux.with_value(|d| d.iter().find(|x| x.id == a.derogation_id).map_or_else(|| "Dérogation".to_string(), |x| x.lieu_libelle.clone()));
                view! { <UnAvis eleve=eleve aptitude=a lieu=lieu ecriture=ecr/> }
            }).collect_view().into_any(),
        }}
        <details>
            <summary>"Enregistrer un nouvel avis d'aptitude"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="av-d" libelle="Dérogation" valeur=derogation options=options/>
                <ChampTexte id="av-a" libelle="Avis rendu le" valeur=avis_le aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="av-j" libelle="Valable jusqu'au" valeur=jusqu aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Enregistrer l'avis"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn UnAvis(eleve: Uuid, aptitude: AptitudeJeune, lieu: String, ecriture: Ecriture) -> impl IntoView {
    let (id, derogation) = (aptitude.id, aptitude.derogation_id);
    let formation = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let conformite = LocalResource::new(move || async move {
        session::client()
            .apprentissage_conformite(eleve, derogation, aujourdhui())
            .await
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&formation.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_formation_securite(id, d)
                .await?;
            Ok("Formation à la sécurité enregistrée.".to_string())
        });
    };
    let choisir = Callback::new(move |(personne, nom): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client()
                .apprentissage_designer_encadrant(id, personne)
                .await?;
            Ok(format!("Encadrant désigné : {nom}."))
        });
    });
    view! {
        <article class="pile carte">
            <h4>{lieu}</h4>
            <p>"Avis du "{aptitude.avis_le.to_string()}", valable jusqu'au "{aptitude.valide_jusqu_au.to_string()}"."</p>
            <p>{aptitude.formation_securite_le.map_or_else(|| "Formation à la sécurité non enregistrée.".to_string(), |d| format!("Formation à la sécurité faite le {d}."))}</p>
            <p>{if aptitude.encadrant_personne_id.is_some() { "Encadrant désigné." } else { "Aucun encadrant désigné." }}</p>
            {move || match conformite.get() {
                Some(Ok(c)) => view! { <p role="status">{texte_conformite(c.mineur, &c.manques)}</p> }.into_any(),
                _ => ().into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("av-f-{id}") libelle="Formation à la sécurité faite le" valeur=formation aide="AAAA-MM-JJ"/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la formation"</Bouton></div>
            </form>
            <details>
                <summary>"Désigner l'encadrant"</summary>
                <RecherchePersonneInterne id=format!("av-e-{id}") libelle="Nom de l'agent" on_choisir=choisir/>
            </details>
        </article>
    }
}

/// Désignation du référent handicap ou mobilité : le précédent est clos la veille par le serveur.
#[component]
pub fn FormReferent(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("handicap".to_string());
    let du = RwSignal::new(String::new());
    Effect::new(move |_| {
        if du.get_untracked().is_empty() {
            du.set(aujourdhui().to_string());
        }
    });
    let erreur = RwSignal::new(None::<String>);
    let choisir = Callback::new(move |(personne, nom): (Uuid, String)| {
        let d = match date_saisie(&du.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .apprentissage_designer_referent(&n, personne, d)
                .await?;
            Ok(format!("Référent désigné : {nom}."))
        });
    });
    view! {
        <details>
            <summary>"Désigner un référent"</summary>
            <Selection id="rf-n" libelle="Nature" valeur=nature options=vec![
                ("handicap".to_string(), "Référent handicap".to_string()),
                ("mobilite".to_string(), "Référent mobilité".to_string()),
            ]/>
            <ChampTexte id="rf-d" libelle="À partir du" valeur=du aide="AAAA-MM-JJ"/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <RecherchePersonneInterne id="rf-r" libelle="Nom de l'agent" on_choisir=choisir/>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conformite_et_cible() {
        assert!(texte_conformite(false, &[]).starts_with("Majeur"));
        assert!(texte_conformite(true, &[]).contains("en règle"));
        assert_eq!(
            texte_conformite(true, &["avis".to_string(), "encadrant".to_string()]),
            "Mineur : il manque avis, encadrant."
        );
        let id = "00000000-0000-4000-8000-000000000001";
        assert_eq!(
            cible_saisie(&format!("groupe:{id}")).map(|c| c.0.is_some()),
            Some(true)
        );
        assert_eq!(
            cible_saisie(&format!("activite:{id}")).map(|c| c.1.is_some()),
            Some(true)
        );
        assert!(cible_saisie("groupe:x").is_none());
        assert!(cible_saisie("").is_none());
    }
}
