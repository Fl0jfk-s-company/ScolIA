//! Une session d'examen (socle 38, EX-W1) : `/web/examens/sessions/:id`. Épreuves (ajout, modification, annulation),
//! public et candidats de chaque épreuve (calculés par le serveur à la date de l'épreuve, R-EX4), planification,
//! duplication, annulation de la session et exemption d'un candidat. Le serveur décide de tout : l'écran dit ce qui
//! reste à régler avant de planifier et traduit ses refus.

use ent_types::examens::{
    CandidatExamenDto, CiblePublicDto, DuplicationSessionDto, EpreuveExamenDto, PublicExamenDto,
    SessionDetailDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Dialogue, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::commun::{DialogueMotif, GardeExamens};
use super::modele::{
    brouillon_depuis_epreuve, debut_texte, debut_texte_utc, duree_texte, libelle_etat_epreuve,
    libelle_etat_session, libelle_nature_epreuve, libelle_nature_session, libelle_regle_notes,
    libelle_statut_candidat, options_nature_epreuve, periode, points_a_regler, ton_etat_epreuve,
    ton_etat_session, valider_duplication, valider_epreuve, valider_modif_epreuve, valider_motif,
    BrouillonEpreuve,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;

use super::gestes::VoisinsSession;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageSessionExamen() -> impl IntoView {
    view! {
        <Title text="Session d'examen"/>
        <GardeExamens titre="Session d'examen">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let version = RwSignal::new(0u32);
    let detail = LocalResource::new(move || {
        let _ = version.get();
        let id = id.get();
        async move {
            match id {
                Some(id) => session_web::client().examens_session(id).await,
                None => Err(ApiError::Introuvable(
                    "identifiant de session invalide".into(),
                )),
            }
        }
    });
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Session"</span>
        </nav>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la session…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Detail d=d version=version/> }.into_any(),
        }}
    }
}

#[component]
fn Detail(d: SessionDetailDto, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let s = d.session.clone();
    let id = s.id;
    let etat = s.etat.clone();
    let brouillon = etat == "brouillon";
    let active = etat != "annulee";
    let a_regler = points_a_regler(&s, &d.epreuves);
    let titre_dup = RwSignal::new(format!("{} (copie)", s.titre));
    let decalage = RwSignal::new(String::new());
    let erreur_dup = RwSignal::new(None::<String>);
    let ouvert_dup = RwSignal::new(false);
    let ouvert_annul = RwSignal::new(false);
    let version_session = s.version;
    let publie = s.calendrier_publie;
    let planifiee = etat == "planifiee";
    let confirmer_publication = RwSignal::new(false);
    let publier = Callback::new(move |_| {
        confirmer_publication.set(false);
        ecriture.lancer(async move {
            let n = session_web::client().examens_calendrier_publier(id).await?;
            Ok(format!(
                "Calendrier publié : {n} élève(s) et leurs responsables prévenus."
            ))
        });
    });
    let planifier = Callback::new(move |_| {
        ecriture.lancer(async move {
            session_web::client()
                .examens_session_planifier(id, version_session)
                .await?;
            Ok("Session planifiée.".to_string())
        });
    });
    let dupliquer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_duplication(&titre_dup.get_untracked(), &decalage.get_untracked()) {
            Err(m) => erreur_dup.set(Some(m)),
            Ok((titre, decalage_jours)) => {
                erreur_dup.set(None);
                ouvert_dup.set(false);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_session_dupliquer(
                            id,
                            &DuplicationSessionDto {
                                titre,
                                decalage_jours,
                            },
                        )
                        .await?;
                    Ok("Session dupliquée en brouillon : ses dates sont à valider.".to_string())
                });
            }
        }
    };
    let annuler = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            session_web::client()
                .examens_session_annuler(id, &motif)
                .await?;
            Ok("Session annulée.".to_string())
        });
    });
    let epreuves = StoredValue::new(d.epreuves.clone());
    let en_edition = RwSignal::new(None::<EpreuveExamenDto>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <header class="exa-entete">
            <h2 class="vs-section-titre">{s.titre.clone()}</h2>
            <p>
                <Badge libelle=libelle_etat_session(&etat) ton=ton_etat_session(&etat)/>
                " "
                {publie.then(|| view! { <Badge libelle="Calendrier publié" ton=TonEtat::Ok/> " " })}
                <span class="texte-attenue">{format!(
                    "{} · {} · {}",
                    libelle_nature_session(&s.nature),
                    periode(s.du, s.au),
                    libelle_regle_notes(&s.regle_notes)
                )}</span>
            </p>
        </header>
        {(!a_regler.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Avant de planifier">
                <ul>{a_regler.iter().map(|p| view! { <li>{p.clone()}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {move || {
            let m = moteur.get();
            (m.a("examens.session_gerer") && active).then(|| view! {
                <div class="exa-actions">
                    {brouillon.then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=planifier>"Planifier la session"</Bouton>
                    })}
                    {(planifiee && !publie).then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| confirmer_publication.set(true))>"Publier le calendrier"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_dup.set(true))>"Dupliquer pour l'an prochain"</Bouton>
                    {m.a("examens.parametrer").then(|| view! {
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert_annul.set(true))>"Annuler la session"</Bouton>
                    })}
                </div>
            })
        }}
        <Confirmation ouvert=confirmer_publication id="exa-publier" titre="Publier le calendrier ?"
            message="Les élèves de la session et leurs responsables seront prévenus. Un avis envoyé ne se reprend pas."
            libelle_confirmer="Publier et prévenir" on_confirmer=publier/>
        <Dialogue ouvert=ouvert_dup titre="Dupliquer la session" id="exa-dup">
            <form on:submit=dupliquer novalidate=true>
                <p>"La copie est un brouillon : mêmes épreuves, sans public ni candidat. Les dates décalées sont à valider."</p>
                <ChampTexte id="exa-dup-titre" libelle="Titre de la nouvelle session" valeur=titre_dup requis=true/>
                <ChampTexte id="exa-dup-decalage" libelle="Décalage en jours" valeur=decalage genre="number"
                    aide="Vide : 364 jours, la même semaine un an plus tard."/>
                {move || erreur_dup.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_dup.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire soumettre=true>"Dupliquer"</Bouton>
                </div>
            </form>
        </Dialogue>
        <DialogueMotif ouvert=ouvert_annul id="exa-annul" titre="Annuler la session"
            message="L'annulation est définitive : les épreuves de la session sont annulées avec elle et les candidats et leurs responsables sont prévenus."
            libelle_confirmer="Annuler la session" controle=valider_motif on_confirmer=annuler/>
        <section aria-labelledby="exa-epreuves">
            <h3 id="exa-epreuves" class="vs-section-titre">"Épreuves"</h3>
            {move || if epreuves.with_value(Vec::is_empty) {
                view! { <EtatVide titre="Aucune épreuve" message="Cette session n'a pas encore d'épreuve."/> }.into_any()
            } else {
                view! {
                    <ul class="jvs-liste">
                        <For each=move || epreuves.get_value()
                             key=|e| (e.id, e.version, e.etat.clone())
                             let:e>
                            <CarteEpreuve e=e session_active=active en_edition=en_edition ecriture=ecriture/>
                        </For>
                    </ul>
                }.into_any()
            }}
        </section>
        {move || (moteur.get().a("examens.session_gerer") && active).then(|| view! { <Conflits session=id/> })}
        {move || moteur.get().a("examens.session_gerer").then(|| view! { <VoisinsSession session=id/> })}
        {move || {
            let m = moteur.get();
            (m.a("examens.session_gerer") && active).then(|| view! {
                <FormulaireEpreuve session=id en_edition=en_edition ecriture=ecriture/>
            })
        }}
    }
}

fn libelle_conflit(nature: &str, detail: Option<&str>) -> String {
    match (nature, detail) {
        ("sortie", Some(d)) => format!("En sortie : {d}"),
        ("surveillant_en_sortie", Some(d)) => format!("Surveillant accompagnant la sortie : {d}"),
        ("surveillant_en_conseil", Some(d)) => {
            format!("Surveillant attendu en conseil de classe : {d}")
        }
        ("stage", _) => "En stage".to_string(),
        ("exclusion", _) => "Exclu ce jour-là".to_string(),
        _ => "En sortie".to_string(),
    }
}

/// EXA-132 : ce qui croise une épreuve ; rien n'est résolu tout seul.
#[component]
fn Conflits(session: Uuid) -> impl IntoView {
    let donnees =
        LocalResource::new(
            move || async move { session_web::client().examens_conflits(session).await },
        );
    view! {
        <section aria-labelledby="exa-conflits">
            <h3 id="exa-conflits" class="vs-section-titre">"Absences prévisibles"</h3>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Recherche des conflits…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune sortie, aucun stage ni exclusion ne croise les épreuves."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|c| view! {
                        <li class="jvs-ligne exa-ligne">
                            <p><strong>{c.personne}</strong>" · "{libelle_conflit(&c.nature, c.detail.as_deref())}</p>
                            <p class="texte-attenue">{format!("{} · {}", c.epreuve, debut_texte_utc(c.debut))}</p>
                        </li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CarteEpreuve(
    e: EpreuveExamenDto,
    session_active: bool,
    en_edition: RwSignal<Option<EpreuveExamenDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = e.id;
    let prevue = e.etat == "prevue";
    let ouvert = RwSignal::new(false);
    let ouvert_annul = RwSignal::new(false);
    let annuler = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            session_web::client()
                .examens_epreuve_annuler(id, &motif)
                .await?;
            Ok("Épreuve annulée.".to_string())
        });
    });
    let e_modif = e.clone();
    let materiel = e.materiel.clone();
    view! {
        <li class="jvs-ligne exa-ligne">
            <h4 class="exa-ligne__titre">{e.libelle.clone()}</h4>
            <Badge libelle=libelle_etat_epreuve(&e.etat) ton=ton_etat_epreuve(&e.etat)/>
            <p class="texte-attenue">{format!(
                "{} · {} · {}{}",
                libelle_nature_epreuve(&e.nature),
                debut_texte(&e),
                duree_texte(e.duree_minutes),
                if e.anonymat { " · copies anonymes" } else { "" }
            )}</p>
            {materiel.map(|m| view! { <p class="texte-attenue">{format!("Matériel : {m}")}</p> })}
            {(prevue && session_active).then(|| view! {
                <div class="exa-actions">
                    <LienBouton href=format!("/web/examens/epreuves/{id}") variante=Variante::Secondaire>"Salles et surveillances"</LienBouton>
                    <LienBouton href=format!("/web/examens/epreuves/{id}/suivi") variante=Variante::Secondaire>"Fraudes, oraux et CCF"</LienBouton>
                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Public et candidats : {}", e.libelle)
                        on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                        {move || if ouvert.get() { "Masquer le public" } else { "Public et candidats" }}
                    </Bouton>
                    {move || {
                        let m = moteur.get();
                        let e2 = e_modif.clone();
                        let lib = e2.libelle.clone();
                        let lib2 = lib.clone();
                        m.a("examens.session_gerer").then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Modifier l'épreuve : {lib}")
                                on_click=Callback::new(move |_| en_edition.set(Some(e2.clone())))>"Modifier"</Bouton>
                            {m.a("examens.parametrer").then(|| view! {
                                <Bouton variante=Variante::Danger libelle_accessible=format!("Annuler l'épreuve : {lib2}")
                                    on_click=Callback::new(move |_| ouvert_annul.set(true))>"Annuler l'épreuve"</Bouton>
                            })}
                        })
                    }}
                </div>
                <DialogueMotif ouvert=ouvert_annul id=format!("exa-annul-ep-{id}") titre="Annuler l'épreuve"
                    message="L'épreuve est annulée définitivement, avec son public et ses candidats."
                    libelle_confirmer="Annuler l'épreuve" controle=valider_motif on_confirmer=annuler/>
                <Show when=move || ouvert.get()>
                    <PanneauPublic epreuve=id/>
                </Show>
            })}
        </li>
    }
}

// ── Public et candidats d'une épreuve ──────────────────────────────────────────────────────────

#[component]
fn PanneauPublic(epreuve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let publics = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_public(epreuve).await }
    });
    let candidats = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_candidats(epreuve).await }
    });
    let referentiel = LocalResource::new(|| async {
        let c = session_web::client();
        let niveaux = c.niveaux().await;
        let classes = c.classes(aujourdhui()).await;
        (niveaux, classes)
    });
    let recalculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session_web::client()
                .examens_candidats_recalculer(epreuve)
                .await?;
            Ok(format!(
                "Candidats recalculés : {} ajouté(s), {} retiré(s).",
                r.ajoutes, r.retires
            ))
        });
    });
    let a_exempter = RwSignal::new(None::<(Uuid, String)>);
    let ouvert_ex = RwSignal::new(false);
    let exempter = Callback::new(move |motif: String| {
        if let Some((id, _)) = a_exempter.get_untracked() {
            ecriture.lancer(async move {
                session_web::client()
                    .examens_candidat_exempter(id, &motif)
                    .await?;
                Ok("Candidat exempté.".to_string())
            });
        }
    });
    view! {
        <div class="exa-panneau">
            <RetourEcriture ecriture=ecriture/>
            <h5 class="exa-panneau__titre">"Public concerné"</h5>
            {move || match (publics.get(), referentiel.get()) {
                (Some(Ok(l)), Some((niveaux, classes))) => {
                    let noms_n: Vec<(Uuid, String)> = niveaux.map(|v| v.into_iter().map(|n| (n.id, n.libelle)).collect()).unwrap_or_default();
                    let noms_c: Vec<(Uuid, String)> = classes.map(|v| v.into_iter().map(|c| (c.id, c.libelle)).collect()).unwrap_or_default();
                    let peut = moteur.get().a("examens.session_gerer");
                    view! { <ListePublic liste=l noms_n=noms_n noms_c=noms_c epreuve=epreuve peut=peut ecriture=ecriture/> }.into_any()
                }
                (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| publics.refetch())/> }.into_any(),
                _ => view! { <Squelette lignes=2 libelle="Chargement du public…"/> }.into_any(),
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <AjoutPublic epreuve=epreuve referentiel=referentiel ecriture=ecriture/>
            })}
            <h5 class="exa-panneau__titre">"Candidats"</h5>
            <p class="texte-attenue">"Les candidats sont calculés à la date de l'épreuve : un élève sorti du public est retiré, jamais supprimé."</p>
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=recalculer>"Recalculer les candidats"</Bouton>
            })}
            {move || match candidats.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des candidats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun candidat" message="Aucun élève ne correspond au public à la date de l'épreuve."/> }.into_any(),
                Some(Ok(l)) => view! { <TableCandidats l=l a_exempter=a_exempter ouvert=ouvert_ex/> }.into_any(),
            }}
            <DialogueMotif ouvert=ouvert_ex id=format!("exa-exempt-{epreuve}") titre="Exempter un candidat"
                message="L'exemption se fait une seule fois et ne se défait pas. Le motif est conservé."
                libelle_confirmer="Exempter" controle=valider_motif on_confirmer=exempter/>
        </div>
    }
}

fn nom_public(p: &PublicExamenDto, noms_n: &[(Uuid, String)], noms_c: &[(Uuid, String)]) -> String {
    let cherche =
        |l: &[(Uuid, String)], id: Uuid| l.iter().find(|(i, _)| *i == id).map(|(_, n)| n.clone());
    if let Some(n) = p.niveau_id {
        return format!(
            "Niveau : {}",
            cherche(noms_n, n).unwrap_or_else(|| "non listé".to_string())
        );
    }
    if let Some(c) = p.classe_id {
        return format!(
            "Classe : {}",
            cherche(noms_c, c).unwrap_or_else(|| "non listée".to_string())
        );
    }
    if p.groupe_id.is_some() {
        return "Un groupe".to_string();
    }
    "Un élève désigné".to_string()
}

#[component]
fn ListePublic(
    liste: Vec<PublicExamenDto>,
    noms_n: Vec<(Uuid, String)>,
    noms_c: Vec<(Uuid, String)>,
    epreuve: Uuid,
    peut: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    if liste.is_empty() {
        return view! { <p class="texte-attenue">"Aucun public choisi : aucun candidat tant qu'un niveau, une classe ou un élève n'est pas ajouté."</p> }.into_any();
    }
    view! {
        <ul class="exa-public">
            {liste.into_iter().map(|p| {
                let nom = nom_public(&p, &noms_n, &noms_c);
                let pid = p.id;
                let nom_acc = nom.clone();
                view! {
                    <li>
                        <span>{nom}</span>
                        {peut.then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=ent_web_ui::Taille::Compacte
                                libelle_accessible=format!("Retirer du public : {nom_acc}")
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session_web::client().examens_public_retirer(epreuve, pid).await?;
                                    Ok("Public retiré.".to_string())
                                }))>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}

/// Niveaux et classes proposés pour choisir un public (chaque liste peut échouer séparément).
type Referentiel = (
    Result<Vec<ent_types::referentiel_admin::NiveauDto>, ApiError>,
    Result<Vec<ent_types::referentiel::ClasseDto>, ApiError>,
);

#[component]
fn AjoutPublic(
    epreuve: Uuid,
    referentiel: LocalResource<Referentiel>,
    ecriture: Ecriture,
) -> impl IntoView {
    let genre = RwSignal::new("classe".to_string());
    let choix = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let ajouter = move |cible: CiblePublicDto| {
        erreur.set(None);
        ecriture.lancer(async move {
            let r = session_web::client()
                .examens_public_ajouter(epreuve, &cible)
                .await?;
            Ok(format!("Public ajouté : {} candidat(s).", r.candidats))
        });
    };
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let g = genre.get_untracked();
        if g == "eleve" {
            match eleve.get_untracked() {
                Some((id, _)) => ajouter(CiblePublicDto {
                    eleve_id: Some(id),
                    ..Default::default()
                }),
                None => erreur.set(Some("Choisissez un élève.".to_string())),
            }
            return;
        }
        match choix.get_untracked().parse::<Uuid>() {
            Ok(id) if g == "niveau" => ajouter(CiblePublicDto {
                niveau_id: Some(id),
                ..Default::default()
            }),
            Ok(id) => ajouter(CiblePublicDto {
                classe_id: Some(id),
                ..Default::default()
            }),
            Err(_) => erreur.set(Some("Faites un choix dans la liste.".to_string())),
        }
    };
    view! {
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <Selection id=format!("exa-pub-genre-{epreuve}") libelle="Ajouter au public" valeur=genre
                options=vec![
                    ("classe".to_string(), "Une classe".to_string()),
                    ("niveau".to_string(), "Un niveau".to_string()),
                    ("eleve".to_string(), "Un élève".to_string()),
                ]/>
            {move || {
                let g = genre.get();
                choix.set(String::new());
                match (g.as_str(), referentiel.get()) {
                    ("eleve", _) => match eleve.get() {
                        Some((_, nom)) => view! {
                            <p><strong>{format!("Élève : {nom}")}</strong></p>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer d'élève"</Bouton>
                        }.into_any(),
                        None => view! {
                            <RechercheEleve id=format!("exa-pub-eleve-{epreuve}") libelle="Élève (nom ou prénom)" action="Ajouter l'élève"
                                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom))))/>
                        }.into_any(),
                    },
                    (_, None) => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                    ("niveau", Some((n, _))) => {
                        let o: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                            .chain(n.unwrap_or_default().into_iter().filter(|x| x.actif).map(|x| (x.id.to_string(), x.libelle)))
                            .collect();
                        view! { <Selection id=format!("exa-pub-choix-{epreuve}") libelle="Niveau" valeur=choix options=o requis=true/> }.into_any()
                    }
                    (_, Some((_, c))) => {
                        let o: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                            .chain(c.unwrap_or_default().into_iter().map(|x| (x.id.to_string(), x.libelle)))
                            .collect();
                        view! { <Selection id=format!("exa-pub-choix-{epreuve}") libelle="Classe" valeur=choix options=o requis=true/> }.into_any()
                    }
                }
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter au public"</Bouton>
        </form>
    }
}

#[component]
fn TableCandidats(
    l: Vec<CandidatExamenDto>,
    a_exempter: RwSignal<Option<(Uuid, String)>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let n = l.len();
    view! {
        <p class="texte-attenue">{format!("{n} candidat(s).")}</p>
        <table class="exa-table">
            <caption class="ui-sr">"Candidats de l'épreuve"</caption>
            <thead><tr><th scope="col">"Nom"</th><th scope="col">"Prénom"</th><th scope="col">"Statut"</th><th scope="col">"Actions"</th></tr></thead>
            <tbody>
                {l.into_iter().map(|c| {
                    let id = c.id;
                    let nom = format!("{} {}", c.prenom, c.nom);
                    let nom_acc = nom.clone();
                    let exempte = c.statut == "exempte";
                    view! {
                        <tr>
                            <td>{c.nom.clone()}</td>
                            <td>{c.prenom.clone()}</td>
                            <td>
                                <Badge libelle=libelle_statut_candidat(&c.statut) ton=if exempte { TonEtat::Info } else { TonEtat::Neutre }/>
                                {c.motif_exemption.clone().map(|m| view! { <span class="texte-attenue">{format!(" Motif : {m}")}</span> })}
                            </td>
                            <td>
                                {move || (!exempte && moteur.get().a("examens.parametrer")).then(|| {
                                    let nom = nom.clone();
                                    view! {
                                        <Bouton variante=Variante::Secondaire taille=ent_web_ui::Taille::Compacte
                                            libelle_accessible=format!("Exempter {nom_acc}")
                                            on_click=Callback::new(move |_| { a_exempter.set(Some((id, nom.clone()))); ouvert.set(true); })>"Exempter"</Bouton>
                                    }
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ── Ajout et modification d'une épreuve ────────────────────────────────────────────────────────

#[component]
fn FormulaireEpreuve(
    session: Uuid,
    en_edition: RwSignal<Option<EpreuveExamenDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("ecrit".to_string());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let duree = RwSignal::new("60".to_string());
    let materiel = RwSignal::new(String::new());
    let anonymat = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    // Choisir « Modifier » sur une épreuve remplit le formulaire ; « Annuler la modification » le vide.
    Effect::new(move |_| {
        if let Some(e) = en_edition.get() {
            let b = brouillon_depuis_epreuve(&e);
            libelle.set(b.libelle);
            nature.set(b.nature);
            jour.set(b.jour);
            heure.set(b.heure);
            duree.set(b.duree);
            materiel.set(b.materiel);
            anonymat.set(b.anonymat);
        }
    });
    let lire = move || BrouillonEpreuve {
        libelle: libelle.get_untracked(),
        nature: nature.get_untracked(),
        jour: jour.get_untracked(),
        heure: heure.get_untracked(),
        duree: duree.get_untracked(),
        materiel: materiel.get_untracked(),
        anonymat: anonymat.get_untracked(),
    };
    let vider = move || {
        libelle.set(String::new());
        materiel.set(String::new());
        en_edition.set(None);
    };
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = lire();
        match en_edition.get_untracked() {
            Some(lue) => match valider_modif_epreuve(&b, &lue) {
                Err(m) => erreur.set(Some(m)),
                Ok(m) => {
                    erreur.set(None);
                    let id = lue.id;
                    ecriture.lancer(async move {
                        session_web::client()
                            .examens_epreuve_modifier(id, &m)
                            .await?;
                        vider();
                        Ok("Épreuve modifiée.".to_string())
                    });
                }
            },
            None => match valider_epreuve(&b) {
                Err(m) => erreur.set(Some(m)),
                Ok(n) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session_web::client()
                            .examens_epreuve_ajouter(session, &n)
                            .await?;
                        vider();
                        Ok("Épreuve ajoutée.".to_string())
                    });
                }
            },
        }
    };
    let options_anonymat = vec![
        (String::new(), "Règle de l'établissement".to_string()),
        ("oui".to_string(), "Oui, copies anonymes".to_string()),
        ("non".to_string(), "Non".to_string()),
    ];
    view! {
        <section aria-labelledby="exa-ep-form">
            <h3 id="exa-ep-form" class="vs-section-titre">
                {move || if en_edition.with(Option::is_some) { "Modifier l'épreuve" } else { "Ajouter une épreuve" }}
            </h3>
            <p class="texte-attenue">"Le jour et l'heure sont ceux de l'établissement (heure de Paris)."</p>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="exa-ep-libelle" libelle="Intitulé" valeur=libelle requis=true aide="Par exemple « Mathématiques »."/>
                <Selection id="exa-ep-nature" libelle="Nature" valeur=nature options=options_nature_epreuve() requis=true/>
                <ChampTexte id="exa-ep-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="exa-ep-heure" libelle="Heure de début" valeur=heure genre="time" requis=true/>
                <ChampTexte id="exa-ep-duree" libelle="Durée de base (minutes)" valeur=duree genre="number" requis=true
                    aide="De 5 minutes à 12 heures. Les majorations de temps s'ajoutent à cette durée."/>
                <ZoneTexte id="exa-ep-materiel" libelle="Matériel autorisé ou fourni" valeur=materiel/>
                <Selection id="exa-ep-anonymat" libelle="Copies anonymes" valeur=anonymat options=options_anonymat/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="exa-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                        {move || if en_edition.with(Option::is_some) { "Enregistrer la modification" } else { "Ajouter l'épreuve" }}
                    </Bouton>
                    {move || en_edition.with(Option::is_some).then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { vider(); erreur.set(None); })>"Annuler la modification"</Bouton>
                    })}
                </div>
            </form>
        </section>
    }
}
