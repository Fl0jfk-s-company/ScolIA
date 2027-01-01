//! **Registre des visiteurs** (`/web/visiteurs`, socle 14, AC0) : qui est dans l'établissement, arrivée, départ, export.

use ent_types::accueil::VisiteDto;
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::acces::{AccesAccueil, PostureAccueil};
use super::courrier::{Livraisons, Rapprochements, Rattacher};
use super::modele::{corps_visite, libelle, MOTIFS_VISITE};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageVisiteurs() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let presents = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().visiteurs_presents().await }
    });
    let (du, au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    Effect::new(move |_| {
        let j = aujourdhui();
        au.set(j.to_string());
        du.set((j - chrono::Duration::days(30)).to_string());
    });
    view! {
        <Title text="Visiteurs"/>
        <EnTetePage
            surtitre="Accueil".to_string()
            titre="Visiteurs".to_string()
            sous_titre="Qui est dans l'établissement en ce moment, et le registre des passages.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <PostureAccueil/>
        <Appelant/>
        {move || match presents.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des visiteurs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
            Some(Ok(p)) => view! {
                <section aria-labelledby="vis-presents">
                    <h2 id="vis-presents" class="vs-section-titre">{format!("Présents ({} personne(s))", p.personnes)}</h2>
                    {p.visites.is_empty().then(|| view! { <EtatVide titre="Personne" message="Aucun visiteur présent."/> })}
                    <ul class="dis-personnes">
                        {p.visites.into_iter().map(|v| view! { <Visite v=v ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {(!p.depart_non_enregistre.is_empty()).then(|| view! {
                        <h3>"Départ non enregistré (jours précédents)"</h3>
                        <ul class="dis-personnes">
                            {p.depart_non_enregistre.into_iter().map(|v| view! { <Visite v=v ecriture=ecriture/> }).collect_view()}
                        </ul>
                    })}
                </section>
            }.into_any(),
        }}
        <Arrivee ecriture=ecriture/>
        <Rapprochements version=version/>
        <AccesAccueil version=version/>
        <Livraisons/>
        <section aria-labelledby="vis-registre">
            <h2 id="vis-registre" class="vs-section-titre">"Exporter le registre"</h2>
            <div class="dis-ligne">
                <ChampTexte id="vis-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="vis-au" libelle="au" valeur=au genre="date"/>
            </div>
            <a class="ui-btn ui-btn--secondaire" download="registre-visiteurs.csv"
                href=move || format!("/web/api/accueil/visites/csv?du={}&au={}", du.get(), au.get())>"Télécharger (CSV)"</a>
        </section>
    }
}

#[component]
fn Visite(v: VisiteDto, ecriture: Ecriture) -> impl IntoView {
    let id = v.id;
    let nom = format!(
        "{} {}",
        v.prenom.clone().unwrap_or_default(),
        v.nom.clone().unwrap_or_else(|| "(effacé)".into())
    );
    let depart = move |_| {
        ecriture.lancer(async move {
            session::client()
                .depart_visite(id)
                .await
                .map(|_| "Départ enregistré.".to_string())
        })
    };
    view! {
        <li class="dis-personne">
            <p><strong>{nom}</strong>{v.organisme.clone().map(|o| format!(" · {o}"))}</p>
            <p class="texte-attenue">
                {libelle(&MOTIFS_VISITE, &v.motif)}
                {v.service_visite.clone().map(|s| format!(" · vient voir {s}"))}
                {format!(" · arrivé le {}", v.arrivee_le.with_timezone(&chrono::Local).format("%d/%m à %H:%M"))}
                {v.badge_numero.clone().map(|b| format!(" · badge {b}"))}
                {(v.nb_accompagnants > 0).then(|| format!(" · {} accompagnant(s)", v.nb_accompagnants))}
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(depart)>"Enregistrer le départ"</Bouton>
            </div>
            <Rattacher visite=id ecriture=ecriture/>
        </li>
    }
}

#[component]
fn Arrivee(ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let organisme = RwSignal::new(String::new());
    let motif = RwSignal::new("rendez_vous".to_string());
    let service = RwSignal::new(String::new());
    let badge = RwSignal::new(String::new());
    let piece = RwSignal::new(false);
    let accompagnants = RwSignal::new(String::new());
    let alerte = RwSignal::new(None::<String>);
    let enregistrer = move |_| match corps_visite(
        &nom.get_untracked(),
        &prenom.get_untracked(),
        &organisme.get_untracked(),
        &motif.get_untracked(),
        &service.get_untracked(),
        &badge.get_untracked(),
        piece.get_untracked(),
        &accompagnants.get_untracked(),
    ) {
        Ok(b) => ecriture.lancer(async move {
            let v = session::client().enregistrer_visite(&b).await?;
            alerte.try_set(v.acces_refuse);
            for s in [nom, prenom, organisme, service, badge, accompagnants] {
                s.try_set(Default::default());
            }
            piece.try_set(false);
            Ok("Arrivée enregistrée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section aria-labelledby="vis-arrivee">
            <h2 id="vis-arrivee" class="vs-section-titre">"Enregistrer une arrivée"</h2>
            {move || alerte.get().map(|c| view! {
                <p role="alert" class="ui-alerte">
                    <strong>"Ce nom correspond à un accès refusé. Vérifiez avec la direction. Consigne : "</strong>{c}
                </p>
            })}
            <div class="dis-ligne">
                <ChampTexte id="vis-nom" libelle="Nom" valeur=nom requis=true/>
                <ChampTexte id="vis-prenom" libelle="Prénom" valeur=prenom requis=true/>
                <ChampTexte id="vis-org" libelle="Organisme (facultatif)" valeur=organisme/>
                <Selection id="vis-motif" libelle="Motif" valeur=motif
                    options={MOTIFS_VISITE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <ChampTexte id="vis-service" libelle="Personne ou service visité" valeur=service requis=true/>
                <ChampTexte id="vis-badge" libelle="Badge remis (facultatif)" valeur=badge/>
                <ChampTexte id="vis-acc" libelle="Accompagnants" valeur=accompagnants genre="number"/>
                <Case id="vis-piece" libelle="Pièce d'identité vue" coche=piece/>
            </div>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer l'arrivée"</Bouton>
            </div>
        </section>
    }
}

/// « Qui appelle ? » : retrouve une personne du dossier par son numéro (ACS-331), sans afficher de coordonnées.
#[component]
fn Appelant() -> impl IntoView {
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let voit = Memo::new(move |_| moteur.get().a("accueil.remise"));
    let numero = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<Result<Vec<String>, String>>);
    let chercher = move |_| {
        let n = numero.get_untracked();
        leptos::task::spawn_local(async move {
            let r = session::client().reconnaitre_appelant(&n).await;
            resultat.try_set(Some(
                r.map(|l| {
                    l.into_iter()
                        .map(|a| {
                            let liens = if a.liens.is_empty() {
                                "aucun élève lié".to_string()
                            } else {
                                a.liens.join(", ")
                            };
                            let verif = a.verifie_le.map_or_else(
                                || "numéro jamais vérifié".to_string(),
                                |d| format!("numéro vérifié le {}", d.format("%d/%m/%Y")),
                            );
                            format!("{} {} : {liens} ({verif})", a.prenom, a.nom)
                        })
                        .collect()
                })
                .map_err(|e| e.message_utilisateur()),
            ));
        });
    };
    view! {
        <Show when=move || voit.get()>
            <section aria-labelledby="vis-appelant">
                <h2 id="vis-appelant" class="vs-section-titre">"Qui appelle ?"</h2>
                <ChampTexte id="vis-numero" libelle="Numéro de téléphone" valeur=numero genre="tel"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Chercher"</Bouton>
                {move || resultat.get().map(|r| match r {
                    Err(m) => view! { <p role="alert">{m}</p> }.into_any(),
                    Ok(l) if l.is_empty() => view! { <p>"Numéro inconnu : marquez la déclaration « à confirmer » et rappelez au numéro du dossier."</p> }.into_any(),
                    Ok(l) => view! { <ul>{l.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul> }.into_any(),
                })}
            </section>
        </Show>
    }
}
