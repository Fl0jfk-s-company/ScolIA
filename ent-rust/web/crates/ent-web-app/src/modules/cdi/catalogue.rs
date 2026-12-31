//! Catalogue du CDI : recherche, fiche d'un document, notices (saisie et modification), exemplaires (création, statut,
//! désherbage, historique). Le serveur juge des droits, des doublons, des transitions de statut et des versions.

use ent_types::cdi::{
    NoticeDto, ADAPTATIONS, DEVENIRS_RETRAIT, ETATS_EXEMPLAIRE, MODES_ACQUISITION, NATURES,
    NIVEAUX_LECTURE, ROLES_AUTEUR, STATUTS_EXEMPLAIRE,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::fusion::{FusionAuteurs, FusionNotice};
use super::modele::{
    composer_exemplaires, composer_notice, composer_retrait, composer_statut, exemplaire_actif,
    libelle_nature, ligne_exemplaire, ligne_notice, phrase_disponibilite, saisie_depuis_notice,
    DroitsCdi, SaisieNotice, PAGE,
};
use super::options_de;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

type Requete = (String, String, bool, i64);

#[component]
pub fn Catalogue(droits: DroitsCdi) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let retirees = RwSignal::new(false);
    let requete = RwSignal::new((String::new(), String::new(), false, 0i64));
    let ouverte = RwSignal::new(None::<Uuid>);
    let nouvelle = RwSignal::new(false);
    let resultats = LocalResource::new(move || {
        let (t, n, r, p): Requete = requete.get();
        async move {
            session::client()
                .cdi_notices(&t, &n, r, PAGE + 1, p * PAGE)
                .await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| resultats.refetch()));
    let chercher = Callback::new(move |_| {
        requete.set((
            q.get_untracked(),
            nature.get_untracked(),
            retirees.get_untracked(),
            0,
        ));
    });
    view! {
        <section aria-labelledby="cdi-recherche">
            <h2 id="cdi-recherche" class="vs-section-titre">"Chercher un document"</h2>
            <form class="cdi-recherche" on:submit=move |ev| { ev.prevent_default(); chercher.run(()); }>
                <ChampTexte id="cdi-q" libelle="Titre, auteur, ISBN ou cote" valeur=q genre="search"/>
                <Selection id="cdi-nature" libelle="Nature" valeur=nature options=options_de(NATURES, Some("Toutes"))/>
                {droits.cataloguer.then(|| view! { <Case id="cdi-retirees" libelle="Inclure les notices retirées" coche=retirees/> })}
                <Bouton soumettre=true>"Chercher"</Bouton>
            </form>
            {droits.cataloguer.then(|| view! {
                <p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| nouvelle.update(|v| *v = !*v))>
                        {move || if nouvelle.get() { "Fermer la saisie" } else { "Ajouter un document au catalogue" }}
                    </Bouton>
                </p>
            })}
        </section>
        <RetourEcriture ecriture=ecriture/>
        {droits.cataloguer.then(|| view! { <FusionAuteurs/> })}
        {move || nouvelle.get().then(|| view! {
            <FormNotice initial=None ecriture=ecriture on_fini=Callback::new(move |_| nouvelle.set(false))/>
        })}
        {move || ouverte.get().map(|id| view! {
            <FicheNotice id=id droits=droits ouverte=ouverte liste=resultats/>
        })}
        <section aria-labelledby="cdi-resultats" aria-live="polite">
            <h2 id="cdi-resultats" class="vs-section-titre">"Résultats"</h2>
            {move || match resultats.get() {
                None => view! { <Squelette lignes=4 libelle="Recherche en cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun document trouvé" message="Essayez un autre mot, ou retirez le filtre de nature."/>
                }.into_any(),
                Some(Ok(mut l)) => {
                    let suite = l.len() as i64 > PAGE;
                    l.truncate(PAGE as usize);
                    let page = requete.with(|r| r.3);
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|n| {
                                let (id, texte, retiree) = (n.id, ligne_notice(&n), n.etat != "active");
                                view! {
                                    <li class="voy-ligne">
                                        <span>{texte}</span>
                                        {retiree.then(|| view! { <Badge libelle="Retirée"/> })}
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>
                                            "Voir la fiche"
                                        </Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <nav class="cdi-pages" aria-label="Pages de résultats">
                            <Bouton variante=Variante::Discret desactive=Signal::derive(move || page == 0) on_click=Callback::new(move |_| {
                                requete.update(|r| r.3 = (r.3 - 1).max(0));
                            })>"Page précédente"</Bouton>
                            <span>{format!("Page {}", page + 1)}</span>
                            <Bouton variante=Variante::Discret desactive=!suite on_click=Callback::new(move |_| {
                                requete.update(|r| r.3 += 1);
                            })>"Page suivante"</Bouton>
                        </nav>
                    }.into_any()
                }
            }}
        </section>
    }
}

type Liste = LocalResource<Result<Vec<NoticeDto>, ApiError>>;

#[component]
fn FicheNotice(
    id: Uuid,
    droits: DroitsCdi,
    ouverte: RwSignal<Option<Uuid>>,
    liste: Liste,
) -> impl IntoView {
    let notice = LocalResource::new(move || async move { session::client().cdi_notice(id).await });
    let exemplaires =
        LocalResource::new(move || async move { session::client().cdi_exemplaires(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        notice.refetch();
        exemplaires.refetch();
        liste.refetch();
    }));
    let modification = RwSignal::new(false);
    let retrait = RwSignal::new(false);
    view! {
        <section class="cdi-fiche" aria-labelledby="cdi-fiche-titre">
            <h2 id="cdi-fiche-titre" class="vs-section-titre">"Fiche du document"</h2>
            <p>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.set(None))>"Fermer la fiche"</Bouton>
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match notice.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la fiche…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| notice.refetch())/> }.into_any(),
                Some(Ok(n)) => view! { <DetailNotice n=n droits=droits ecriture=ecriture modification=modification retrait=retrait ouverte=ouverte/> }.into_any(),
            }}
            <h3 class="vs-section-titre">"Exemplaires"</h3>
            {move || match exemplaires.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des exemplaires…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exemplaires.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun exemplaire en inventaire."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| view! { <LigneExemplaire e=e droits=droits ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {droits.exemplaires.then(|| view! { <AjouterExemplaires notice=id ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn DetailNotice(
    n: NoticeDto,
    droits: DroitsCdi,
    ecriture: Ecriture,
    modification: RwSignal<bool>,
    retrait: RwSignal<bool>,
    ouverte: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let id = n.id;
    let active = n.etat == "active";
    let lignes: Vec<String> = [
        Some(format!("Nature : {}", libelle_nature(&n.nature))),
        n.sous_titre.clone().map(|s| format!("Sous-titre : {s}")),
        (!n.auteurs.is_empty())
            .then(|| format!("Auteurs : {}", super::modele::auteurs_texte(&n.auteurs))),
        n.editeur.clone().map(|e| format!("Éditeur : {e}")),
        n.annee.map(|a| format!("Année : {a}")),
        n.isbn13.clone().map(|i| format!("ISBN : {i}")),
        n.cote.clone().map(|c| format!("Cote : {c}")),
        (!n.sujets.is_empty()).then(|| {
            format!(
                "Sujets : {}",
                n.sujets
                    .iter()
                    .map(|s| s.libelle.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }),
        n.avertissement.clone().map(|a| format!("À savoir : {a}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let resume = n.resume.clone();
    let lien = n
        .lien_ressource
        .clone()
        .filter(|l| l.starts_with("https://"));
    let dispo = phrase_disponibilite(&n);
    let titre = n.titre.clone();
    let pour_form = n.clone();
    view! {
        <article>
            <h3>{titre}</h3>
            <p><Badge libelle=dispo/></p>
            <ul class="voy-liste voy-liste--simple">
                {lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}
            </ul>
            {resume.map(|r| view! { <p>{r}</p> })}
            {lien.map(|l| view! { <p><a href=l.clone() rel="noopener noreferrer" target="_blank">"Ouvrir la ressource (nouvel onglet)"</a></p> })}
            <p class="cdi-actions">
                {active.then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let r = session::client().cdi_reserver(id).await?;
                            Ok(format!("Réservation enregistrée{}.", r.rang.map(|x| format!(" : rang {x} dans la file")).unwrap_or_default()))
                        })
                    })>"Réserver ce document"</Bouton>
                })}
                {(droits.cataloguer && active).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| modification.update(|v| *v = !*v))>
                        {move || if modification.get() { "Annuler la modification" } else { "Modifier la notice" }}
                    </Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| retrait.set(true))>"Retirer du catalogue"</Bouton>
                })}
            </p>
            {(droits.cataloguer && active).then(|| view! { <FusionNotice garder=id ecriture=ecriture/> })}
            <Confirmation
                ouvert=retrait
                id="cdi-retrait-notice"
                titre="Retirer ce document du catalogue ?"
                message="La notice n'apparaîtra plus dans les recherches. Le serveur refuse si des exemplaires sont encore dans l'inventaire : désherbez-les d'abord."
                libelle_confirmer="Retirer la notice"
                danger=true
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().cdi_retirer_notice(id).await?;
                        ouverte.set(None);
                        Ok("Notice retirée du catalogue.".to_string())
                    })
                })
            />
            {move || modification.get().then(|| view! {
                <FormNotice initial=Some(pour_form.clone()) ecriture=ecriture on_fini=Callback::new(move |_| modification.set(false))/>
            })}
        </article>
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Saisie d'une notice
// ---------------------------------------------------------------------------------------------------------------

#[component]
fn FormNotice(
    initial: Option<NoticeDto>,
    ecriture: Ecriture,
    on_fini: Callback<()>,
) -> impl IntoView {
    let base = initial.clone();
    let notice_id = initial.as_ref().map(|n| n.id);
    let depart = initial
        .as_ref()
        .map(saisie_depuis_notice)
        .unwrap_or_else(|| SaisieNotice {
            nature: "livre".into(),
            niveau: "tous".into(),
            adaptation: "aucune".into(),
            auteur_role: "auteur".into(),
            ..SaisieNotice::default()
        });
    let nature = RwSignal::new(depart.nature.clone());
    let titre = RwSignal::new(depart.titre.clone());
    let sous_titre = RwSignal::new(depart.sous_titre.clone());
    let editeur = RwSignal::new(depart.editeur.clone());
    let collection = RwSignal::new(depart.collection.clone());
    let annee = RwSignal::new(depart.annee.clone());
    let isbn = RwSignal::new(depart.isbn.clone());
    let pages = RwSignal::new(depart.pages.clone());
    let niveau = RwSignal::new(depart.niveau.clone());
    let resume = RwSignal::new(depart.resume.clone());
    let cote = RwSignal::new(depart.cote.clone());
    let adaptation = RwSignal::new(depart.adaptation.clone());
    let avertissement = RwSignal::new(depart.avertissement.clone());
    let lien = RwSignal::new(depart.lien_ressource.clone());
    let serie = RwSignal::new(depart.serie_id.clone());
    let rang = RwSignal::new(depart.rang_serie.clone());
    let auteur = RwSignal::new(depart.auteur_id.clone());
    let role = RwSignal::new(depart.auteur_role.clone());
    let sujet = RwSignal::new(depart.sujet_id.clone());
    let doublon = RwSignal::new(false);
    let recherche_auteur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let autorites = LocalResource::new(move || {
        let t = recherche_auteur.get();
        async move { session::client().cdi_autorites(&t).await }
    });
    let sujets = LocalResource::new(|| async { session::client().cdi_sujets().await });
    let series = LocalResource::new(|| async { session::client().cdi_series_editoriales().await });
    let ident = StoredValue::new(
        notice_id
            .map(|i| i.to_string())
            .unwrap_or_else(|| "nouvelle".to_string()),
    );
    let identifiant = move |c: &str| format!("cdi-n-{}-{c}", ident.get_value());
    view! {
        <section class="cdi-formulaire" aria-labelledby=identifiant("titre-form")>
            <h3 id=identifiant("titre-form")>{if notice_id.is_some() { "Modifier la notice" } else { "Nouvelle notice" }}</h3>
            <Selection id=identifiant("nature") libelle="Nature" valeur=nature options=options_de(NATURES, None) requis=true/>
            <ChampTexte id=identifiant("titre") libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id=identifiant("sous-titre") libelle="Sous-titre" valeur=sous_titre/>
            <ChampTexte id=identifiant("recherche-auteur") libelle="Chercher un auteur dans le référentiel" valeur=recherche_auteur genre="search"/>
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucun auteur".to_string()))
                    .chain(autorites.get().and_then(|r| r.ok()).unwrap_or_default().into_iter().map(|a| {
                        let nom = match a.prenom.as_deref().filter(|p| !p.is_empty()) {
                            Some(p) => format!("{p} {}", a.nom),
                            None => a.nom.clone(),
                        };
                        (a.id.to_string(), nom)
                    }))
                    .collect();
                let options = avec_valeur_courante(options, &auteur.get_untracked());
                view! { <Selection id=identifiant("auteur") libelle="Auteur" valeur=auteur options=options/> }
            }}
            <Selection id=identifiant("role") libelle="Rôle de l'auteur" valeur=role options=options_de(ROLES_AUTEUR, None)/>
            <ChampTexte id=identifiant("editeur") libelle="Éditeur" valeur=editeur/>
            <ChampTexte id=identifiant("collection") libelle="Collection" valeur=collection/>
            <ChampTexte id=identifiant("annee") libelle="Année de parution" valeur=annee genre="number" inputmode="numeric"/>
            <ChampTexte id=identifiant("isbn") libelle="ISBN (10 ou 13 chiffres)" valeur=isbn/>
            <ChampTexte id=identifiant("pages") libelle="Nombre de pages" valeur=pages genre="number" inputmode="numeric"/>
            <Selection id=identifiant("niveau") libelle="Niveau de lecture" valeur=niveau options=options_de(NIVEAUX_LECTURE, None)/>
            <Selection id=identifiant("adaptation") libelle="Adaptation" valeur=adaptation options=options_de(ADAPTATIONS, None)/>
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucun sujet".to_string()))
                    .chain(sujets.get().and_then(|r| r.ok()).unwrap_or_default().into_iter().map(|s| (s.id.to_string(), s.libelle)))
                    .collect();
                let options = avec_valeur_courante(options, &sujet.get_untracked());
                view! { <Selection id=identifiant("sujet") libelle="Sujet" valeur=sujet options=options/> }
            }}
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Hors série".to_string()))
                    .chain(series.get().and_then(|r| r.ok()).unwrap_or_default().into_iter().map(|s| (s.id.to_string(), s.titre)))
                    .collect();
                let options = avec_valeur_courante(options, &serie.get_untracked());
                view! { <Selection id=identifiant("serie") libelle="Série" valeur=serie options=options/> }
            }}
            <ChampTexte id=identifiant("rang") libelle="Rang dans la série" valeur=rang genre="number" inputmode="numeric"/>
            <ChampTexte id=identifiant("cote") libelle="Cote" valeur=cote/>
            <ZoneTexte id=identifiant("resume") libelle="Résumé" valeur=resume/>
            <ChampTexte id=identifiant("avertissement") libelle="À savoir (contenu sensible, public visé…)" valeur=avertissement/>
            <ChampTexte id=identifiant("lien") libelle="Lien de la ressource numérique (https://…)" valeur=lien/>
            <Case id=identifiant("doublon") libelle="J'ai vérifié : ce n'est pas un doublon (à cocher si le serveur en signale un)" coche=doublon/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = SaisieNotice {
                    nature: nature.get_untracked(),
                    titre: titre.get_untracked(),
                    sous_titre: sous_titre.get_untracked(),
                    editeur: editeur.get_untracked(),
                    collection: collection.get_untracked(),
                    annee: annee.get_untracked(),
                    isbn: isbn.get_untracked(),
                    pages: pages.get_untracked(),
                    niveau: niveau.get_untracked(),
                    resume: resume.get_untracked(),
                    cote: cote.get_untracked(),
                    adaptation: adaptation.get_untracked(),
                    avertissement: avertissement.get_untracked(),
                    lien_ressource: lien.get_untracked(),
                    serie_id: serie.get_untracked(),
                    rang_serie: rang.get_untracked(),
                    auteur_id: auteur.get_untracked(),
                    auteur_role: role.get_untracked(),
                    sujet_id: sujet.get_untracked(),
                    confirmer_doublon: doublon.get_untracked(),
                };
                match composer_notice(&s, base.as_ref()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(corps) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            match notice_id {
                                Some(id) => {
                                    session::client().cdi_modifier_notice(id, &corps).await?;
                                    on_fini.run(());
                                    Ok("Notice modifiée.".to_string())
                                }
                                None => {
                                    session::client().cdi_creer_notice(&corps).await?;
                                    on_fini.run(());
                                    Ok("Notice créée. Ajoutez maintenant ses exemplaires depuis sa fiche.".to_string())
                                }
                            }
                        })
                    }
                }
            })>{if notice_id.is_some() { "Enregistrer la modification" } else { "Créer la notice" }}</Bouton>
        </section>
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Exemplaires
// ---------------------------------------------------------------------------------------------------------------

#[component]
fn LigneExemplaire(
    e: ent_types::cdi::ExemplaireDto,
    droits: DroitsCdi,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let version = e.version;
    let actif = exemplaire_actif(&e);
    let texte = ligne_exemplaire(&e);
    let statut = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let devenir = RwSignal::new("pilon".to_string());
    let motif_retrait = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let historique = RwSignal::new(false);
    let identifiant = move |c: &str| format!("cdi-e-{id}-{c}");
    view! {
        <li class="voy-ligne cdi-exemplaire">
            <span>{texte}</span>
            {(!actif).then(|| view! { <Badge libelle="Sorti de l'inventaire"/> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| historique.update(|v| *v = !*v))>
                {move || if historique.get() { "Masquer l'historique" } else { "Historique" }}
            </Bouton>
            {move || historique.get().then(|| view! { <Historique id=id/> })}
            {(droits.exemplaires && actif).then(|| view! {
                <details>
                    <summary>"Changer le statut"</summary>
                    <Selection id=identifiant("statut") libelle="Nouveau statut" valeur=statut options=statuts_choisissables()/>
                    <ChampTexte id=identifiant("motif") libelle="Motif (obligatoire pour « perdu »)" valeur=motif/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_statut(&statut.get_untracked(), &motif.get_untracked(), version) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(c) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cdi_statut_exemplaire(id, &c).await?;
                                    Ok("Statut modifié.".to_string())
                                })
                            }
                        }
                    })>"Enregistrer le statut"</Bouton>
                </details>
                <details>
                    <summary>"Désherber (sortir de l'inventaire)"</summary>
                    <Selection id=identifiant("devenir") libelle="Devenir du document" valeur=devenir options=options_de(DEVENIRS_RETRAIT, None)/>
                    <ChampTexte id=identifiant("motif-retrait") libelle="Motif du désherbage" valeur=motif_retrait requis=true/>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_retrait(&devenir.get_untracked(), &motif_retrait.get_untracked(), version) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(c) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cdi_retirer_exemplaire(id, &c).await?;
                                    Ok("Exemplaire sorti de l'inventaire.".to_string())
                                })
                            }
                        }
                    })>"Sortir de l'inventaire"</Bouton>
                </details>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </li>
    }
}

#[component]
fn Historique(id: Uuid) -> impl IntoView {
    let faits =
        LocalResource::new(move || async move { session::client().cdi_faits_exemplaire(id).await });
    view! {
        {move || match faits.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de l'historique…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| faits.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun fait enregistré."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ol class="cdi-historique">
                    {l.into_iter().map(|f| {
                        let mut t = format!("{} · {}", f.a.format("%d/%m/%Y %H:%M UTC"), f.type_.replace('_', " "));
                        if let (Some(a), Some(b)) = (&f.avant, &f.apres) {
                            t.push_str(&format!(" : {a} → {b}"));
                        } else if let Some(b) = &f.apres {
                            t.push_str(&format!(" : {b}"));
                        }
                        if let Some(m) = &f.motif {
                            t.push_str(&format!(" ({m})"));
                        }
                        view! { <li>{t}</li> }
                    }).collect_view()}
                </ol>
            }.into_any(),
        }}
    }
}

#[component]
fn AjouterExemplaires(notice: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nombre = RwSignal::new("1".to_string());
    let lieu = RwSignal::new(String::new());
    let etat = RwSignal::new("neuf".to_string());
    let acquisition = RwSignal::new("achat".to_string());
    let prix = RwSignal::new(String::new());
    let cote = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let lieux = LocalResource::new(|| async { session::client().cdi_localisations().await });
    view! {
        <section aria-labelledby="cdi-ajout-ex">
            <h3 id="cdi-ajout-ex" class="vs-section-titre">"Ajouter des exemplaires"</h3>
            {move || match lieux.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des lieux de rangement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lieux.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let actifs: Vec<_> = l.into_iter().filter(|x| x.actif).collect();
                    if actifs.is_empty() {
                        return view! { <p class="texte-attenue">"Aucun lieu de rangement : créez-en un dans « Réglages » avant d'ajouter des exemplaires."</p> }.into_any();
                    }
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(actifs.into_iter().map(|x| (x.id.to_string(), x.libelle)))
                        .collect();
                    view! {
                        <Selection id="cdi-ex-lieu" libelle="Rangés à" valeur=lieu options=options requis=true/>
                    }.into_any()
                }
            }}
            <ChampTexte id="cdi-ex-nombre" libelle="Nombre d'exemplaires (1 à 200)" valeur=nombre genre="number" inputmode="numeric"/>
            <Selection id="cdi-ex-etat" libelle="État" valeur=etat options=options_de(ETATS_EXEMPLAIRE, None)/>
            <Selection id="cdi-ex-acq" libelle="Acquisition" valeur=acquisition options=options_de(MODES_ACQUISITION, None)/>
            <ChampTexte id="cdi-ex-prix" libelle="Prix unitaire en euros" valeur=prix inputmode="decimal"/>
            <ChampTexte id="cdi-ex-cote" libelle="Cote de l'exemplaire (si différente de la notice)" valeur=cote/>
            <ChampTexte id="cdi-ex-code" libelle="Code-barres existant (un seul exemplaire, don ou ancien système)" valeur=code/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_exemplaires(notice, &nombre.get_untracked(), &lieu.get_untracked(), &etat.get_untracked(), &acquisition.get_untracked(), &prix.get_untracked(), &cote.get_untracked(), &code.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(c) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let l = session::client().cdi_creer_exemplaires(&c).await?;
                            Ok(format!("{} exemplaire{} créé{}. Codes-barres à imprimer et à coller.", l.len(), if l.len() > 1 { "s" } else { "" }, if l.len() > 1 { "s" } else { "" }))
                        })
                    }
                }
            })>"Ajouter à l'inventaire"</Bouton>
        </section>
    }
}

/// Statuts qu'un humain pose à la main : « en prêt » et « mis de côté » viennent du prêt et de la réservation, « retiré » du désherbage.
fn statuts_choisissables() -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(
        STATUTS_EXEMPLAIRE
            .iter()
            .filter(|(c, _)| !matches!(*c, "en_pret" | "reserve" | "retire"))
            .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
    );
    v
}

/// Une liste tronquée ou filtrée ne doit pas faire afficher « aucun » alors que la valeur courante (envoyée à l'enregistrement) existe.
fn avec_valeur_courante(
    mut options: Vec<(String, String)>,
    courante: &str,
) -> Vec<(String, String)> {
    if !courante.is_empty() && !options.iter().any(|(v, _)| v == courante) {
        options.push((
            courante.to_string(),
            "Valeur actuelle de la notice".to_string(),
        ));
    }
    options
}
