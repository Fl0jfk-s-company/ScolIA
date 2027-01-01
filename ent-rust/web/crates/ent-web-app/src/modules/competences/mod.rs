//! **Compétences** (socle 22, lot C1 ; `22_COMPETENCES.md` §17.1 CMP-100 à CMP-112, §18 R-C2, R-C3, R-C4, R-C17, §20).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Référentiels de l'établissement, création, référentiel national en lecture | `/web/competences/referentiels` | lecture : `competences.lire` ; création : `competences.referentiels_gerer` |
//! | Un référentiel : ses versions, ouverture d'un brouillon | `/web/competences/referentiels/:id` | idem |
//! | Une version : éléments en arbre, ajout, publication, suppression (brouillon) ou retrait (publiée) | `/web/competences/versions/:id` | idem |
//! | Paramètres de l'année par niveau : mode, échelle, méthode de synthèse, seuil, ouverture du bilan | `/web/competences/parametres` | lecture : `competences.lire` ; réglage : `competences.parametrer` |
//!
//! Règles d'écran : le serveur décide de tout (une version publiée ne change plus, la précédente est retirée, un
//! élément publié se retire sans jamais se supprimer, des paramètres figés ne se réécrivent pas, en 3ᵉ le mode
//! « positionnements seuls » n'existe pas) ; l'écran ne propose que ce qui est possible, dit à l'avance ce que la
//! publication refuserait et traduit le refus du serveur. Aucune donnée d'élève dans ce lot. Aucune page n'est
//! bloquée côté client sur l'absence d'un droit : le serveur répond 403 et `ErreurChargement` l'affiche. Texte
//! toujours échappé, jamais de HTML ; aucune réponse n'est gardée (le serveur répond `no-store`).

pub mod modele;
pub mod modeles_fournis;

use ent_types::competences::{
    ElementDto, NouvelElementDto, ReferentielDto, ReferentielNationalDto, VersionDetailDto,
};
use ent_types::referentiel_admin::{AnneeStatutDto, NiveauDto};
use ent_web_api::competences::CorrespondanceDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};
use modele::{
    arbre, brouillon, echelle_reglable, geste_element, libelle_echelle, libelle_echelle_element,
    libelle_etat, libelle_methode, libelle_mode, libelle_nature, libelle_origine, modes_proposes,
    niveau_de_troisieme, obstacles_publication, options_echelles, options_echelles_element,
    options_methodes, options_natures, parents_possibles, peut_ouvrir_brouillon, phrase_element,
    phrase_parametre, resultat_incertain, resume_versions, verifier_element, verifier_referentiel,
    verifier_reglage, versions_recentes, GesteElement, SaisieReglage, ECHELLE_DEFAUT,
    METHODE_DEFAUT, MODE_DEFAUT, OUVERTURE_DEFAUT, SEUIL_DEFAUT,
};

const RACINE: &str = "/web/competences";
const GERER: &str = "competences.referentiels_gerer";
const PARAMETRER: &str = "competences.parametrer";

fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "publiee" => TonEtat::Ok,
        "brouillon" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

// ───────────────────────────── Liste des référentiels ─────────────────────────────

#[component]
pub fn PageReferentiels() -> impl IntoView {
    let recharge = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = recharge.get();
        async { session::client().cmp_referentiels().await }
    });
    let moteur = use_droits_moteur();
    view! {
        <Title text="Référentiels de compétences"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Référentiels de compétences".to_string()
            sous_titre="Les éléments que les professeurs positionnent, par matière ou par diplôme.".to_string()
        >
            <LienBouton href=format!("{RACINE}/parametres") variante=Variante::Secondaire>"Paramètres de l'année"</LienBouton>
        </EnTetePage>
        <Alerte
            niveau=Niveau::Info
            titre="Une version publiée ne change plus : pour corriger, on ouvre un brouillon copié de la version en vigueur, puis on le publie. Aucune donnée d'élève n'est concernée par ces écrans."
        />
        {move || moteur.get().a(GERER).then(|| view! { <CreerReferentiel liste=liste/> })}
        <section class="cmp-section" aria-labelledby="cmp-liste">
            <h2 id="cmp-liste" class="vs-section-titre">"Référentiels de l'établissement"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des référentiels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun référentiel" message="Aucun référentiel d'établissement n'a encore été créé."/>
                }.into_any(),
                Some(Ok(l)) => view! { <TableReferentiels l=l/> }.into_any(),
            }}
        </section>
        <National/>
    }
}

#[component]
fn TableReferentiels(l: Vec<ReferentielDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau cmp-tableau">
            <caption class="ui-sr">"Référentiels de l'établissement : code, libellé, versions"</caption>
            <thead>
                <tr>
                    <th scope="col">"Référentiel"</th>
                    <th scope="col">"Origine"</th>
                    <th scope="col">"Versions"</th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|r| {
                    let href = format!("{RACINE}/referentiels/{}", r.id);
                    let resume = resume_versions(&r);
                    view! {
                        <tr>
                            <th scope="row">
                                <a href=href>{format!("{} — {}", r.code, r.libelle)}</a>
                            </th>
                            <td>{libelle_origine(&r.origine)}</td>
                            <td>{resume}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn CreerReferentiel(liste: LocalResource<Result<Vec<ReferentielDto>, ApiError>>) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let diplome = RwSignal::new(String::new());
    let err_code = RwSignal::new(None::<String>);
    let err_libelle = RwSignal::new(None::<String>);
    let incertain = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        code.set(String::new());
        libelle.set(String::new());
        diplome.set(String::new());
        liste.refetch();
    }));
    let envoyer = Callback::new(move |_| {
        match verifier_referentiel(&code.get_untracked(), &libelle.get_untracked()) {
            Err(e) => {
                err_code.set(e.code);
                err_libelle.set(e.libelle);
            }
            Ok(mut n) => {
                let d = diplome.get_untracked().trim().to_string();
                n.diplome_code = (!d.is_empty()).then_some(d);
                err_code.set(None);
                err_libelle.set(None);
                incertain.set(false);
                ecriture.lancer(async move {
                    match session::client().cmp_creer_referentiel(&n).await {
                        Ok(r) => Ok(format!(
                            "Référentiel « {} » créé : ouvrez-le pour ajouter ses éléments.",
                            r.libelle
                        )),
                        Err(e) => {
                            if resultat_incertain(&e) {
                                incertain.set(true);
                                liste.refetch();
                            }
                            Err(e)
                        }
                    }
                });
            }
        }
    });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-creer">
            <h2 id="cmp-creer" class="vs-section-titre">"Créer un référentiel"</h2>
            <p class="texte-attenue">"Un référentiel est vide à sa création : ouvrez-le ensuite pour ajouter ses blocs, compétences et items dans un brouillon."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || incertain.get().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Le référentiel a peut-être été créé malgré l'erreur : vérifiez la liste avant de réessayer."/>
            })}
            <ChampTexte id="cmp-ref-code" libelle="Code" valeur=code requis=true erreur=err_code
                aide="Par exemple FR-C4. Lettres sans accent, chiffres, point, tiret."/>
            <ChampTexte id="cmp-ref-libelle" libelle="Libellé" valeur=libelle requis=true erreur=err_libelle/>
            <ChampTexte id="cmp-ref-diplome" libelle="Code du diplôme (voie professionnelle, facultatif)" valeur=diplome
                aide="Rempli : c'est le référentiel d'un diplôme (blocs de compétences, compétences, critères)."/>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>
                "Créer le référentiel"
            </Bouton>
        </section>
    }
}

/// Référentiel national : composantes du socle, échelles, attestations. Lecture seule, fourni par ScolIA.
#[component]
fn National() -> impl IntoView {
    let national = LocalResource::new(|| async { session::client().cmp_national().await });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-national">
            <h2 id="cmp-national" class="vs-section-titre">"Référentiel national"</h2>
            <p class="texte-attenue">"Fourni par ScolIA, en lecture seule : un établissement ne le modifie pas."</p>
            {move || match national.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du référentiel national…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| national.refetch())/> }.into_any(),
                Some(Ok(n)) => view! { <VueNational n=n/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn VueNational(n: ReferentielNationalDto) -> impl IntoView {
    view! {
        <details class="cmp-details">
            <summary>{format!("Les {} composantes du socle", n.composantes.len())}</summary>
            <ul class="cmp-liste">
                {n.composantes.into_iter().map(|c| view! {
                    <li><strong>{c.code}</strong>{format!(" — domaine {} : {}", c.domaine, c.libelle_officiel)}</li>
                }).collect_view()}
            </ul>
        </details>
        <details class="cmp-details">
            <summary>{format!("Les {} échelles", n.echelles.len())}</summary>
            <ul class="cmp-liste">
                {n.echelles.into_iter().map(|e| {
                    let niveaux = e.niveaux.iter().map(|x| format!("{}. {}", x.rang, x.libelle)).collect::<Vec<_>>().join(" ; ");
                    view! { <li><strong>{e.libelle}</strong>{format!(" — {niveaux}")}</li> }
                }).collect_view()}
            </ul>
        </details>
        <details class="cmp-details">
            <summary>{format!("Les {} types d'attestation", n.attestations.len())}</summary>
            <ul class="cmp-liste">
                {n.attestations.into_iter().map(|a| view! {
                    <li><strong>{a.libelle}</strong>{format!(" — niveau habituel : {} ({})", a.niveau_habituel, a.source_texte)}</li>
                }).collect_view()}
            </ul>
        </details>
    }
}

// ───────────────────────────── Un référentiel ─────────────────────────────

#[component]
pub fn PageReferentiel() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let recharge = RwSignal::new(0u32);
    let referentiel = LocalResource::new(move || {
        let _ = recharge.get();
        async move {
            match id() {
                Some(i) => session::client().cmp_referentiel(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Référentiel de compétences"/>
        {move || match referentiel.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du référentiel…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Référentiel introuvable" message="Il n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href=format!("{RACINE}/referentiels") variante=Variante::Secondaire>"Retour aux référentiels"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiel.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <VueReferentiel r=r recharge=recharge/> }.into_any(),
        }}
    }
}

#[component]
fn VueReferentiel(r: ReferentielDto, recharge: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let navigate = use_navigate();
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    let referentiel_id = r.id;
    let peut_ouvrir = peut_ouvrir_brouillon(&r);
    let brouillon_ouvert = brouillon(&r).map(|b| b.id);
    let ouvrir = Callback::new(move |_| {
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let d = session::client()
                .cmp_ouvrir_brouillon(referentiel_id)
                .await?;
            navigate(
                &format!("{RACINE}/versions/{}", d.version.id),
                Default::default(),
            );
            Ok(format!(
                "Brouillon {} ouvert, copié de la version en vigueur.",
                d.version.numero
            ))
        });
    });
    let versions = versions_recentes(&r)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    view! {
        <EnTetePage
            surtitre="Compétences".to_string()
            titre=format!("{} — {}", r.code, r.libelle)
            sous_titre=format!("Référentiel {}. {}", libelle_origine(&r.origine).to_lowercase(), resume_versions(&r))
        >
            <LienBouton href=format!("{RACINE}/referentiels") variante=Variante::Secondaire>"Tous les référentiels"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || (moteur.get().a(GERER) && peut_ouvrir).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Pour corriger ou compléter ce référentiel, ouvrez un brouillon : il reprend la version en vigueur, sans les éléments retirés."/>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(move |_| confirmer.set(true))>
                "Ouvrir un brouillon"
            </Bouton>
        })}
        {brouillon_ouvert.map(|b| view! {
            <Alerte niveau=Niveau::Info titre="Un brouillon est ouvert : un seul brouillon à la fois.">
                <a href=format!("{RACINE}/versions/{b}")>"Reprendre le brouillon"</a>
            </Alerte>
        })}
        <section class="cmp-section" aria-labelledby="cmp-versions">
            <h2 id="cmp-versions" class="vs-section-titre">"Versions"</h2>
            {if versions.is_empty() {
                view! { <EtatVide titre="Aucune version" message="Ce référentiel n'a pas encore de version."/> }.into_any()
            } else {
                view! {
                    <table class="ui-tableau cmp-tableau">
                        <caption class="ui-sr">"Versions du référentiel, de la plus récente à la plus ancienne"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Version"</th>
                                <th scope="col">"État"</th>
                                <th scope="col">"Éléments"</th>
                                <th scope="col">"Valable"</th>
                                <th scope="col">"Publiée le"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {versions.into_iter().map(|v| {
                                let valable = match (v.valable_du, v.valable_au) {
                                    (Some(d), Some(a)) => format!("du {} au {}", date_complete(d), date_complete(a)),
                                    (Some(d), None) => format!("depuis le {}", date_complete(d)),
                                    _ => "—".to_string(),
                                };
                                let publiee = v.publie_le.map(date_heure_paris).unwrap_or_else(|| "—".to_string());
                                view! {
                                    <tr>
                                        <th scope="row">
                                            <a href=format!("{RACINE}/versions/{}", v.id)>{format!("Version {}", v.numero)}</a>
                                        </th>
                                        <td><Badge libelle=libelle_etat(&v.etat) ton=ton_etat(&v.etat)/></td>
                                        <td>{v.nb_elements}</td>
                                        <td>{valable}</td>
                                        <td>{publiee}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
        </section>
        <ConfirmationDetaillee
            ouvert=confirmer
            id="cmp-brouillon-confirmer"
            titre="Ouvrir un brouillon ?"
            message=Signal::derive(|| "Un brouillon sera créé à partir de la version en vigueur. Rien ne change pour les professeurs tant qu'il n'est pas publié.".to_string())
            libelle_confirmer="Ouvrir le brouillon"
            on_confirmer=ouvrir
        />
    }
}

// ───────────────────────────── Une version ─────────────────────────────

#[component]
pub fn PageVersion() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let recharge = RwSignal::new(0u32);
    let detail = LocalResource::new(move || {
        let _ = recharge.get();
        async move {
            match id() {
                Some(i) => session::client().cmp_version(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Version d'un référentiel"/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la version…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Version introuvable" message="Elle n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href=format!("{RACINE}/referentiels") variante=Variante::Secondaire>"Retour aux référentiels"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <VueVersion d=d recharge=recharge/> }.into_any(),
        }}
    }
}

#[component]
fn VueVersion(d: VersionDetailDto, recharge: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    let est_brouillon = d.version.etat == "brouillon";
    let version_id = d.version.id;
    let obstacles = obstacles_publication(&d);
    let publiable = est_brouillon && obstacles.is_empty();
    let confirmer_publication = RwSignal::new(false);
    let cible_suppression = RwSignal::new(None::<ElementDto>);
    let confirmer_suppression = RwSignal::new(false);
    let cible_retrait = RwSignal::new(None::<ElementDto>);
    let confirmer_retrait = RwSignal::new(false);
    let cible_modification = RwSignal::new(None::<ElementDto>);

    let publier = Callback::new(move |_| {
        ecriture.lancer(async move {
            let v = session::client().cmp_publier(version_id).await?;
            Ok(format!(
                "Version {} publiée : elle ne changera plus.",
                v.version.numero
            ))
        });
    });
    let supprimer = Callback::new(move |_| {
        let Some(e) = cible_suppression.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().cmp_supprimer_element(e.id).await?;
            Ok(format!("Élément {} supprimé du brouillon.", e.code))
        });
    });
    let retirer = Callback::new(move |_| {
        let Some(e) = cible_retrait.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().cmp_retirer_element(e.id).await?;
            Ok(format!(
                "Élément {} retiré : il n'est plus proposé, il reste lisible.",
                e.code
            ))
        });
    });

    let lignes = arbre(&d.elements);
    let peut_adapter = d.peut_adapter && est_brouillon;
    let cible_adaptation = RwSignal::new(None::<ElementDto>);
    let detail_pour_gestes = StoredValue::new(d.clone());
    let valable = match (d.version.valable_du, d.version.valable_au) {
        (Some(du), Some(au)) => {
            format!("Valable du {} au {}.", date_complete(du), date_complete(au))
        }
        (Some(du), None) => format!("En vigueur depuis le {}.", date_complete(du)),
        _ => "Pas encore publiée.".to_string(),
    };
    let elements_pour_formulaire = d.elements.clone();
    let retour = format!("{RACINE}/referentiels/{}", d.referentiel_id);
    let etat = d.version.etat.clone();
    let numero = d.version.numero;
    view! {
        <EnTetePage
            surtitre="Compétences".to_string()
            titre=format!("Version {numero}")
            sous_titre=valable
        >
            <LienBouton href=retour variante=Variante::Secondaire>"Le référentiel"</LienBouton>
        </EnTetePage>
        <p><Badge libelle=libelle_etat(&etat) ton=ton_etat(&etat)/>{format!(" {} élément(s) affiché(s)", d.elements.len())}</p>
        <RetourEcriture ecriture=ecriture/>
        {(etat == "retiree").then(|| view! {
            <Alerte niveau=Niveau::Info titre="Version retirée : remplacée par une version plus récente. Son contenu ne change plus et reste lisible."/>
        })}
        {(etat == "publiee").then(|| view! {
            <Alerte niveau=Niveau::Info titre="Version en vigueur : elle ne se modifie plus. Un élément se retire (il reste lisible) ; pour d'autres changements, ouvrez un brouillon depuis le référentiel."/>
        })}
        {est_brouillon.then(|| {
            let obstacles = obstacles.clone();
            view! {
                {(!obstacles.is_empty()).then(|| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Avant de publier">
                        <ul class="cmp-liste">{obstacles.into_iter().map(|o| view! { <li>{o}</li> }).collect_view()}</ul>
                    </Alerte>
                })}
                {move || moteur.get().a(GERER).then(|| view! {
                    <Bouton variante=Variante::Primaire
                        desactive=Signal::derive(move || ecriture.en_cours.get() || !publiable)
                        on_click=Callback::new(move |_| confirmer_publication.set(true))>
                        "Publier cette version"
                    </Bouton>
                })}
            }
        })}
        <section class="cmp-section" aria-labelledby="cmp-elements">
            <h2 id="cmp-elements" class="vs-section-titre">"Éléments"</h2>
            {if lignes.is_empty() {
                view! { <EtatVide titre="Aucun élément" message="Cette version est vide."/> }.into_any()
            } else {
                view! {
                    <table class="ui-tableau cmp-tableau">
                        <caption class="ui-sr">"Éléments de la version, parents avant enfants"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Code"</th>
                                <th scope="col">"Libellé"</th>
                                <th scope="col">"Nature"</th>
                                <th scope="col">"Composante"</th>
                                <th scope="col">"Échelle"</th>
                                <th scope="col"><span class="ui-sr">"Actions"</span></th>
                            </tr>
                        </thead>
                        <tbody>
                            {lignes.into_iter().map(|l| {
                                let e = l.element.clone();
                                let niveau_classe = format!("cmp-niv cmp-niv-{}", l.profondeur.min(5));
                                let geste = detail_pour_gestes.with_value(|d| geste_element(d, &e));
                                let phrase = phrase_element(&l);
                                let retire = e.retire_le.is_some();
                                let famille = e.libelle_famille.clone();
                                let e_action = e.clone();
                                let e_adapter = modele::adaptable(&e).then(|| e.clone());
                                let e_echelle = e.clone();
                                let e_modif = e.clone();
                                view! {
                                    <tr class=if retire { "cmp-retire" } else { "" }>
                                        <th scope="row">
                                            <span class=niveau_classe>{e.code.clone()}</span>
                                            <span class="ui-sr">{format!(" ({phrase})")}</span>
                                        </th>
                                        <td>
                                            {e.libelle_officiel.clone()}
                                            {famille.map(|f| view! { <span class="cmp-famille">{format!("Pour la famille : {f}")}</span> })}
                                        </td>
                                        <td>{libelle_nature(&e.nature)}{e.adapte.then_some(" adapté")}{retire.then_some(" (retiré)")}</td>
                                        <td>{e.composante.clone().unwrap_or_else(|| "—".to_string())}</td>
                                        <td>
                                            {echelle_reglable(&e).then(|| view! { <EchelleElement element=e_echelle.clone() modifiable=est_brouillon/> })}
                                        </td>
                                        <td>
                                            {(est_brouillon && !retire).then(|| {
                                                let x = e_modif.clone();
                                                view! {
                                                    <Bouton variante=Variante::Secondaire
                                                        libelle_accessible=format!("Modifier l'élément {}", x.code)
                                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                                        on_click=Callback::new(move |_| cible_modification.set(Some(x.clone())))>"Modifier"</Bouton>
                                                }
                                            })}
                                            {e_adapter.filter(|_| peut_adapter).map(|x| view! {
                                                <Bouton variante=Variante::Secondaire
                                                    libelle_accessible=format!("Créer un élément adapté de l'élément {}", x.code)
                                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                                    on_click=Callback::new(move |_| cible_adaptation.set(Some(x.clone())))>"Adapter"</Bouton>
                                            })}
                                            {move || {
                                                if !moteur.get().a(GERER) { return ().into_any(); }
                                                let e_clic = e_action.clone();
                                                match geste {
                                                    GesteElement::Supprimer => view! {
                                                        <Bouton variante=Variante::Secondaire
                                                            libelle_accessible=format!("Supprimer l'élément {}", e_clic.code)
                                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                                            on_click=Callback::new(move |_| {
                                                                cible_suppression.set(Some(e_clic.clone()));
                                                                confirmer_suppression.set(true);
                                                            })>"Supprimer"</Bouton>
                                                    }.into_any(),
                                                    GesteElement::Retirer => view! {
                                                        <Bouton variante=Variante::Secondaire
                                                            libelle_accessible=format!("Retirer l'élément {}", e_clic.code)
                                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                                            on_click=Callback::new(move |_| {
                                                                cible_retrait.set(Some(e_clic.clone()));
                                                                confirmer_retrait.set(true);
                                                            })>"Retirer"</Bouton>
                                                    }.into_any(),
                                                    GesteElement::Aucun => ().into_any(),
                                                }
                                            }}
                                        </td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
        </section>
        {move || cible_adaptation.get().map(|e| view! { <AdapterUnElement ordinaire=e cible=cible_adaptation ecriture=ecriture/> })}
        {move || cible_modification.get().map(|e| view! { <ModifierUnElement element=e cible=cible_modification ecriture=ecriture/> })}
        {(d.version.numero > 1).then_some(move || moteur.get().a(GERER).then(|| view! {
            <Correspondances version_id=version_id ecriture=ecriture/>
        }))}
        {est_brouillon.then_some(move || moteur.get().a(GERER).then(|| {
            let elements = elements_pour_formulaire.clone();
            let existants = elements.clone();
            view! {
                <AjouterElement version_id=version_id elements=elements ecriture=ecriture/>
                <ImporterElements version_id=version_id elements=existants ecriture=ecriture/>
            }
        }))}
        <ConfirmationDetaillee
            ouvert=confirmer_publication
            id="cmp-publier-confirmer"
            titre="Publier cette version ?"
            message=Signal::derive(move || format!("La version {numero} deviendra la version en vigueur et ne pourra plus être modifiée. La version précédente sera retirée : son contenu reste lisible."))
            libelle_confirmer="Publier"
            on_confirmer=publier
        />
        <ConfirmationDetaillee
            ouvert=confirmer_suppression
            id="cmp-supprimer-confirmer"
            titre="Supprimer cet élément ?"
            message=Signal::derive(move || cible_suppression.get().map(|e| format!("L'élément « {} — {} » sera supprimé de ce brouillon.", e.code, e.libelle_officiel)).unwrap_or_default())
            libelle_confirmer="Supprimer"
            danger=true
            on_confirmer=supprimer
        />
        <ConfirmationDetaillee
            ouvert=confirmer_retrait
            id="cmp-retirer-confirmer"
            titre="Retirer cet élément ?"
            message=Signal::derive(move || cible_retrait.get().map(|e| format!("L'élément « {} — {} » ne sera plus proposé aux professeurs.", e.code, e.libelle_officiel)).unwrap_or_default())
            rappel=Signal::derive(|| "Il reste lisible dans les positionnements déjà faits : il n'est jamais supprimé.".to_string())
            libelle_confirmer="Retirer"
            danger=true
            on_confirmer=retirer
        />
    }
}

/// Échelle propre d'un élément (lot C7a) : CECRL pour une langue vivante, LSL au lycée, acquis d'un diplôme. Se règle
/// **sur un brouillon seulement** (R-C3) ; sans réglage, l'élément suit l'échelle de l'année du niveau de l'élève.
#[component]
fn EchelleElement(element: ElementDto, modifiable: bool) -> impl IntoView {
    let id = element.id;
    let code = element.code.clone();
    let recharge = RwSignal::new(0u32);
    let courante = LocalResource::new(move || {
        let _ = recharge.get();
        async move { session::client().cmp_element_echelle(id).await }
    });
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match courante.get() {
            None => view! { <span class="texte-attenue">"…"</span> }.into_any(),
            Some(Err(_)) => view! { <span class="texte-attenue">"Échelle non lisible"</span> }.into_any(),
            Some(Ok(x)) => {
                let libelle = libelle_echelle_element(x.echelle.as_deref());
                if !(modifiable && moteur.get().a(GERER)) {
                    return view! { <span>{libelle}</span> }.into_any();
                }
                let choix = RwSignal::new(x.echelle.clone().unwrap_or_default());
                let enregistrer = {
                    let code = code.clone();
                    Callback::new(move |_| {
                        let v = choix.get_untracked();
                        let code = code.clone();
                        ecriture.lancer(async move {
                            session::client()
                                .cmp_element_echelle_definir(id, (!v.is_empty()).then_some(v))
                                .await?;
                            Ok(format!("Échelle de l'élément {code} enregistrée."))
                        });
                    })
                };
                view! {
                    <Selection id=format!("cmp-echelle-{id}") libelle=format!("Échelle de {code}") valeur=choix options=options_echelles_element()/>
                    <Bouton variante=Variante::Secondaire
                        libelle_accessible=format!("Enregistrer l'échelle de l'élément {code}")
                        desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=enregistrer>"Enregistrer"</Bouton>
                }.into_any()
            }
        }}
    }
}

/// Élément adapté (ULIS, SEGPA, UPE2A, lot C7b) : même composante et mêmes niveaux que l'élément ordinaire, jamais
/// imprimé « adapté » à un tiers.
#[component]
fn AdapterUnElement(
    ordinaire: ElementDto,
    cible: RwSignal<Option<ElementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = ordinaire.id;
    let titre = format!(
        "Élément adapté de « {} — {} »",
        ordinaire.code, ordinaire.libelle_officiel
    );
    let code = RwSignal::new(format!("{}-A", ordinaire.code));
    let libelle = RwSignal::new(String::new());
    let famille = RwSignal::new(String::new());
    let erreurs = RwSignal::new((None::<String>, None::<String>));
    let envoyer = Callback::new(move |_| {
        match modele::verifier_adaptation(
            &code.get_untracked(),
            &libelle.get_untracked(),
            &famille.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Default::default());
                ecriture.lancer(async move {
                    let e = session::client().cmp_element_adapter(id, &corps).await?;
                    cible.set(None);
                    Ok(format!("Élément adapté {} ajouté au brouillon.", e.code))
                });
            }
        }
    });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-adaptation">
            <h2 id="cmp-adaptation" class="vs-section-titre">{titre}</h2>
            <p class="texte-attenue">"Il reste rattaché à la même composante et aux mêmes niveaux. Le mot « adapté » n'apparaît jamais sur un document remis à un tiers."</p>
            <ChampTexte id="cmp-ad-code" libelle="Code" valeur=code requis=true erreur=Signal::derive(move || erreurs.get().0)/>
            <ChampTexte id="cmp-ad-libelle" libelle="Libellé adapté" valeur=libelle requis=true erreur=Signal::derive(move || erreurs.get().1)/>
            <ChampTexte id="cmp-ad-famille" libelle="Libellé pour la famille" valeur=famille
                aide="Facultatif : sinon, celui de l'élément d'origine."/>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Créer l'élément adapté"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cible.set(None))>"Annuler"</Bouton>
        </section>
    }
}

/// Corriger les libellés d'un élément d'un brouillon (le reste ne change pas).
#[component]
fn ModifierUnElement(
    element: ElementDto,
    cible: RwSignal<Option<ElementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let libelle = RwSignal::new(element.libelle_officiel.clone());
    let famille = RwSignal::new(element.libelle_famille.clone().unwrap_or_default());
    let titre = format!("Modifier l'élément {}", element.code);
    let element = StoredValue::new(element);
    let envoyer = Callback::new(move |_| {
        let e = element.get_value();
        let corps = ent_types::competences::ModifierElementDto {
            libelle_officiel: libelle.get_untracked().trim().to_string(),
            libelle_famille: Some(famille.get_untracked().trim().to_string())
                .filter(|f| !f.is_empty()),
            composante: e.composante,
            ordre: Some(e.ordre),
            niveaux: e.niveaux,
        };
        if corps.libelle_officiel.is_empty() {
            ecriture
                .erreur
                .set(Some("Le libellé est obligatoire.".into()));
            return;
        }
        ecriture.lancer(async move {
            let e = session::client().cmp_modifier_element(e.id, &corps).await?;
            cible.set(None);
            Ok(format!("Élément {} modifié.", e.code))
        });
    });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-modification">
            <h2 id="cmp-modification" class="vs-section-titre">{titre}</h2>
            <ChampTexte id="cmp-mo-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <ChampTexte id="cmp-mo-famille" libelle="Libellé pour la famille" valeur=famille aide="Facultatif."/>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Enregistrer"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cible.set(None))>"Annuler"</Bouton>
        </section>
    }
}

#[component]
fn AjouterElement(
    version_id: Uuid,
    elements: Vec<ElementDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let national = LocalResource::new(|| async { session::client().cmp_national().await });
    let parents = parents_possibles(&elements);
    let elements = StoredValue::new(elements);
    let nature = RwSignal::new("item".to_string());
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let famille = RwSignal::new(String::new());
    let composante = RwSignal::new(String::new());
    let parent = RwSignal::new(String::new());
    let erreurs = RwSignal::new(modele::ErreursElement::default());
    let envoyer = Callback::new(move |_| {
        let r = elements.with_value(|ex| {
            verifier_element(
                &nature.get_untracked(),
                &code.get_untracked(),
                &libelle.get_untracked(),
                &famille.get_untracked(),
                &composante.get_untracked(),
                &parent.get_untracked(),
                ex,
            )
        });
        match r {
            Err(e) => erreurs.set(*e),
            Ok(n) => {
                erreurs.set(Default::default());
                ecriture.lancer(async move {
                    let e = session::client()
                        .cmp_ajouter_element(version_id, &n)
                        .await?;
                    Ok(format!("Élément {} ajouté au brouillon.", e.code))
                });
            }
        }
    });
    let err_nature = Signal::derive(move || erreurs.get().nature);
    let err_code = Signal::derive(move || erreurs.get().code);
    let err_libelle = Signal::derive(move || erreurs.get().libelle);
    let err_famille = Signal::derive(move || erreurs.get().famille);
    let err_composante = Signal::derive(move || erreurs.get().composante);
    let err_parent = Signal::derive(move || erreurs.get().parent);
    view! {
        <section class="cmp-section" aria-labelledby="cmp-ajout">
            <h2 id="cmp-ajout" class="vs-section-titre">"Ajouter un élément"</h2>
            <p class="texte-attenue">"Un item se rattache à une composante du socle ; le libellé famille, facultatif, est celui que les familles liront."</p>
            {move || match national.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des composantes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| national.refetch())/> }.into_any(),
                Some(Ok(n)) => {
                    let mut opts = vec![(String::new(), "Aucune".to_string())];
                    opts.extend(n.composantes.iter().map(|c| (c.code.clone(), format!("{} — {}", c.code, c.libelle_officiel))));
                    let parents = parents.clone();
                    view! {
                        <Selection id="cmp-el-nature" libelle="Nature" valeur=nature options=options_natures() requis=true erreur=err_nature/>
                        <Selection id="cmp-el-parent" libelle="Parent" valeur=parent options=parents erreur=err_parent/>
                        <ChampTexte id="cmp-el-code" libelle="Code" valeur=code requis=true erreur=err_code
                            aide="Unique dans la version. Lettres sans accent, chiffres, point, tiret."/>
                        <ChampTexte id="cmp-el-libelle" libelle="Libellé officiel" valeur=libelle requis=true erreur=err_libelle/>
                        <ChampTexte id="cmp-el-famille" libelle="Libellé pour la famille" valeur=famille erreur=err_famille/>
                        <Selection id="cmp-el-composante" libelle="Composante du socle" valeur=composante options=opts erreur=err_composante
                            aide="Obligatoire pour un item."/>
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>
                            "Ajouter au brouillon"
                        </Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// CMP-114 : quel élément de la version précédente devient quel élément de celle-ci. Rien n'est retenu sans validation.
#[component]
fn Correspondances(version_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let donnees = LocalResource::new(move || {
        let lire = ouvert.get();
        async move {
            if lire {
                Some(session::client().cmp_correspondance(version_id).await)
            } else {
                None
            }
        }
    });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-corr">
            <h2 id="cmp-corr" class="vs-section-titre">"Correspondance avec la version précédente"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Comparer les deux versions"</Bouton>
            {move || match donnees.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <TableCorrespondances version_id=version_id c=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableCorrespondances(
    version_id: Uuid,
    c: CorrespondanceDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let mut options = vec![(String::new(), "Aucun équivalent".to_string())];
    options.extend(
        c.nouveaux
            .iter()
            .map(|n| (n.id.to_string(), format!("{} : {}", n.code, n.libelle))),
    );
    let choix: Vec<(Uuid, String, RwSignal<String>)> = c
        .lignes
        .into_iter()
        .map(|l| {
            let initial = l.retenu.or(l.propose).map(|i| i.to_string());
            (
                l.ancien.id,
                format!("{} : {}", l.ancien.code, l.ancien.libelle),
                RwSignal::new(initial.unwrap_or_default()),
            )
        })
        .collect();
    let valeurs = StoredValue::new(choix.clone());
    let enregistrer = Callback::new(move |_| {
        let paires: Vec<(Uuid, Uuid)> = valeurs.with_value(|v| {
            v.iter()
                .filter_map(|(a, _, s)| Uuid::parse_str(&s.get_untracked()).ok().map(|n| (*a, n)))
                .collect()
        });
        ecriture.lancer(async move {
            let n = session::client()
                .cmp_poser_correspondance(version_id, &paires)
                .await?;
            Ok(format!("{n} correspondance(s) enregistrée(s)."))
        });
    });
    view! {
        {choix.into_iter().map(|(a, libelle, valeur)| view! {
            <Selection id=format!("cmp-corr-{a}") libelle=libelle valeur=valeur options=options.clone()/>
        }).collect_view()}
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Valider la correspondance"</Bouton>
    }
}

/// Saisie d'un référentiel entier (un diplôme, par exemple) en collant les lignes d'un tableur.
#[component]
fn ImporterElements(
    version_id: Uuid,
    elements: Vec<ElementDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let elements = StoredValue::new(elements);
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let modele_choisi = RwSignal::new(String::new());
    let options_modeles: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucun".to_string()))
            .chain(
                modeles_fournis::MODELES
                    .iter()
                    .map(|m| (m.cle.to_string(), m.titre.to_string())),
            )
            .collect();
    let choix = move || {
        let cle = modele_choisi.get();
        modeles_fournis::MODELES.iter().find(|m| m.cle == cle)
    };
    let remplir = Callback::new(move |_| {
        if let Some(m) = modeles_fournis::MODELES
            .iter()
            .find(|m| m.cle == modele_choisi.get_untracked())
        {
            erreur.set(None);
            texte.set(m.lignes());
        }
    });
    let importer = Callback::new(move |_| {
        let lignes =
            match elements.with_value(|ex| modele::lignes_import(&texte.get_untracked(), ex)) {
                Ok(l) => l,
                Err(m) => return erreur.set(Some(m)),
            };
        erreur.set(None);
        let mut ids: std::collections::HashMap<String, Uuid> =
            elements.with_value(|ex| ex.iter().map(|e| (e.code.clone(), e.id)).collect());
        ecriture.lancer(async move {
            let total = lignes.len();
            for (faits, l) in lignes.into_iter().enumerate() {
                let n = NouvelElementDto {
                    parent_id: ids.get(&l.parent_code).copied(),
                    nature: l.nature,
                    code: l.code,
                    libelle_officiel: l.libelle,
                    libelle_famille: None,
                    composante: (!l.composante.is_empty()).then_some(l.composante),
                    ordre: i32::try_from(l.numero).ok(),
                    niveaux: vec![],
                };
                match session::client().cmp_ajouter_element(version_id, &n).await {
                    Ok(e) => {
                        ids.insert(e.code.clone(), e.id);
                    }
                    Err(e) => {
                        erreur.set(Some(format!(
                            "Arrêt à la ligne {} : {faits} élément(s) sur {total} déjà ajouté(s).",
                            l.numero
                        )));
                        return Err(e);
                    }
                }
            }
            texte.set(String::new());
            Ok(format!("{total} élément(s) ajouté(s) au brouillon."))
        });
    });
    view! {
        <section class="cmp-section" aria-labelledby="cmp-import">
            <h2 id="cmp-import" class="vs-section-titre">"Coller plusieurs éléments"</h2>
            <p class="texte-attenue">"Une ligne par élément : nature (bloc, competence, item) ; code ; libellé ; code du parent ; composante du socle (pour un item)."</p>
            <Selection id="cmp-import-modele" libelle="Partir d'un modèle fourni" valeur=modele_choisi options=options_modeles
                aide="Les lignes sont placées ci-dessous pour être relues et modifiées avant l'ajout."/>
            {move || choix().map(|m| view! { <p class="texte-attenue">{m.source}</p> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || choix().is_none()) on_click=remplir>
                "Reprendre ce modèle"
            </Bouton>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
            <ZoneTexte id="cmp-import-lignes" libelle="Lignes" valeur=texte/>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=importer>
                "Ajouter ces éléments"
            </Bouton>
        </section>
    }
}

// ───────────────────────────── Paramètres de l'année ─────────────────────────────

#[component]
pub fn PageParametres() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    view! {
        <Title text="Paramètres des compétences"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Paramètres de l'année".to_string()
            sous_titre="Par niveau : notes ou positionnements, échelle, méthode de synthèse, ouverture du bilan.".to_string()
        >
            <LienBouton href=format!("{RACINE}/referentiels") variante=Variante::Secondaire>"Référentiels"</LienBouton>
        </EnTetePage>
        {move || match (annees.get(), niveaux.get()) {
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| niveaux.refetch())/> }.into_any(),
            (Some(Ok(a)), Some(Ok(n))) => view! { <ContenuParametres annees=a niveaux=n/> }.into_any(),
            _ => view! { <Squelette lignes=5 libelle="Chargement des années et des niveaux…"/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuParametres(annees: Vec<AnneeStatutDto>, niveaux: Vec<NiveauDto>) -> impl IntoView {
    let moteur = use_droits_moteur();
    if annees.is_empty() {
        return view! { <EtatVide titre="Aucune année scolaire" message="Créez d'abord une année scolaire dans le référentiel."/> }.into_any();
    }
    let mut niveaux: Vec<NiveauDto> = niveaux.into_iter().filter(|n| n.actif).collect();
    niveaux.sort_by_key(|n| (n.ordre, n.code.clone()));
    if niveaux.is_empty() {
        return view! { <EtatVide titre="Aucun niveau" message="Aucun niveau actif n'est défini dans le référentiel."/> }.into_any();
    }
    let initiale = annees.iter().find(|a| a.courante).unwrap_or(&annees[0]).id;
    let options_annees: Vec<(String, String)> = annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect();
    let annee = RwSignal::new(initiale.to_string());
    let recharge = RwSignal::new(0u32);
    let parametres = LocalResource::new(move || {
        let _ = recharge.get();
        let a = annee.get();
        async move {
            match Uuid::parse_str(&a) {
                Ok(a) => session::client().cmp_parametres(a).await,
                Err(_) => Ok(vec![]),
            }
        }
    });
    let niveaux = StoredValue::new(niveaux);
    view! {
        <Selection id="cmp-par-annee" libelle="Année scolaire" valeur=annee options=options_annees/>
        {move || match parametres.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des paramètres…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parametres.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let lignes: Vec<_> = niveaux.with_value(|n| n.clone()).into_iter().map(|n| {
                    let reglage = p.iter().find(|x| x.niveau_id == n.id).cloned();
                    (n, reglage)
                }).collect();
                view! {
                    <section class="cmp-section" aria-labelledby="cmp-par-liste">
                        <h2 id="cmp-par-liste" class="vs-section-titre">"Niveaux"</h2>
                        <table class="ui-tableau cmp-tableau">
                            <caption class="ui-sr">"Paramètres de l'année pour chaque niveau"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Niveau"</th>
                                    <th scope="col">"Réglage"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {lignes.into_iter().map(|(n, r)| {
                                    let texte = match &r {
                                        Some(p) => phrase_parametre(p),
                                        None => format!(
                                            "Pas encore réglé : valeurs par défaut ({} ; {} ; synthèse : {} ; au moins {} élément(s)).",
                                            libelle_mode(MODE_DEFAUT), libelle_echelle(ECHELLE_DEFAUT),
                                            libelle_methode(METHODE_DEFAUT).to_lowercase(), SEUIL_DEFAUT
                                        ),
                                    };
                                    let fige = r.as_ref().is_some_and(|p| p.fige);
                                    view! {
                                        <tr>
                                            <th scope="row">{n.libelle.clone()}</th>
                                            <td>{texte}{fige.then(|| view! { <Badge libelle="Figé" ton=TonEtat::Avertissement/> })}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </section>
                }.into_any()
            }
        }}
        {move || moteur.get().a(PARAMETRER).then(|| view! {
            <ReglerNiveau annee=annee niveaux=niveaux parametres=parametres recharge=recharge/>
        })}
    }
    .into_any()
}

#[component]
fn ReglerNiveau(
    annee: RwSignal<String>,
    niveaux: StoredValue<Vec<NiveauDto>>,
    parametres: LocalResource<Result<Vec<ent_types::competences::ParametreDto>, ApiError>>,
    recharge: RwSignal<u32>,
) -> impl IntoView {
    let premier = niveaux.with_value(|n| n[0].id.to_string());
    let niveau = RwSignal::new(premier);
    let mode = RwSignal::new(MODE_DEFAUT.to_string());
    let echelle = RwSignal::new(ECHELLE_DEFAUT.to_string());
    let methode = RwSignal::new(METHODE_DEFAUT.to_string());
    let seuil = RwSignal::new(SEUIL_DEFAUT.to_string());
    let ouverture = RwSignal::new(OUVERTURE_DEFAUT.to_string());
    let erreurs = RwSignal::new(modele::ErreursReglage::default());
    let code_niveau = Memo::new(move |_| {
        let n = niveau.get();
        niveaux.with_value(|v| {
            v.iter()
                .find(|x| x.id.to_string() == n)
                .map(|x| (x.code.clone(), x.libelle.clone()))
        })
    });
    // Le formulaire reprend le réglage existant du niveau choisi (ou les valeurs par défaut annoncées plus haut).
    let courant = Memo::new(move |_| {
        let n = niveau.get();
        let a = annee.get();
        // Pendant un rechargement la ressource garde l'année précédente : on ne retient que l'année choisie.
        parametres.get().and_then(Result::ok).and_then(|l| {
            l.into_iter()
                .find(|p| p.niveau_id.to_string() == n && p.annee_id.to_string() == a)
        })
    });
    Effect::new(move |_| {
        let p = courant.get();
        mode.set(
            p.as_ref()
                .map_or(MODE_DEFAUT, |p| p.mode.as_str())
                .to_string(),
        );
        echelle.set(
            p.as_ref()
                .map_or(ECHELLE_DEFAUT, |p| p.echelle_code.as_str())
                .to_string(),
        );
        methode.set(
            p.as_ref()
                .map_or(METHODE_DEFAUT, |p| p.methode_synthese.as_str())
                .to_string(),
        );
        seuil.set(
            p.as_ref()
                .map_or(SEUIL_DEFAUT, |p| p.seuil_elements)
                .to_string(),
        );
        ouverture.set(
            p.as_ref()
                .map_or(OUVERTURE_DEFAUT, |p| p.ouverture_bilan_jours)
                .to_string(),
        );
        erreurs.set(Default::default());
    });
    // En 3e le mode « positionnements seuls » n'existe pas : un mode devenu impossible revient aux notes.
    Effect::new(move |_| {
        let code = code_niveau.get().map(|(c, _)| c).unwrap_or_default();
        if niveau_de_troisieme(&code) && mode.get_untracked() == "positionnements" {
            mode.set(MODE_DEFAUT.to_string());
        }
    });
    let fige = Memo::new(move |_| courant.get().is_some_and(|p| p.fige));
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    let options_niveaux: Vec<(String, String)> = niveaux.with_value(|v| {
        v.iter()
            .map(|n| (n.id.to_string(), n.libelle.clone()))
            .collect()
    });
    let envoyer = Callback::new(move |_| {
        let (Ok(a), Ok(n)) = (
            Uuid::parse_str(&annee.get_untracked()),
            Uuid::parse_str(&niveau.get_untracked()),
        ) else {
            ecriture.manque("Choisissez l'année et le niveau.");
            return;
        };
        let (code, nom) = code_niveau.get_untracked().unwrap_or_default();
        let (mode, echelle, methode) = (
            mode.get_untracked(),
            echelle.get_untracked(),
            methode.get_untracked(),
        );
        let (seuil, ouverture) = (seuil.get_untracked(), ouverture.get_untracked());
        let saisie = SaisieReglage {
            mode: &mode,
            echelle: &echelle,
            methode: &methode,
            seuil: &seuil,
            ouverture: &ouverture,
        };
        match verifier_reglage(a, n, &code, &saisie) {
            Err(e) => erreurs.set(*e),
            Ok(r) => {
                erreurs.set(Default::default());
                ecriture.lancer(async move {
                    session::client().cmp_regler(&r).await?;
                    Ok(format!("Réglage enregistré pour {nom}."))
                });
            }
        }
    });
    let err_mode = Signal::derive(move || erreurs.get().mode);
    let err_echelle = Signal::derive(move || erreurs.get().echelle);
    let err_methode = Signal::derive(move || erreurs.get().methode);
    let err_seuil = Signal::derive(move || erreurs.get().seuil);
    view! {
        <section class="cmp-section" aria-labelledby="cmp-regler">
            <h2 id="cmp-regler" class="vs-section-titre">"Régler un niveau"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || fige.get().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Ce niveau est figé pour l'année : le premier arrêt des notes l'a verrouillé, il ne se modifie plus."/>
            })}
            <Selection id="cmp-par-niveau" libelle="Niveau" valeur=niveau options=options_niveaux/>
            {move || {
                let code = code_niveau.get().map(|(c, _)| c).unwrap_or_default();
                view! {
                    <Selection id="cmp-par-mode" libelle="Mode de suivi" valeur=mode options=modes_proposes(&code) erreur=err_mode
                        aide=if niveau_de_troisieme(&code) { "En 3e, les notes restent obligatoires." } else { "Notes, positionnements, ou les deux." }/>
                }
            }}
            <Selection id="cmp-par-echelle" libelle="Échelle" valeur=echelle options=options_echelles() erreur=err_echelle/>
            <Selection id="cmp-par-methode" libelle="Méthode de synthèse" valeur=methode options=options_methodes() erreur=err_methode/>
            <ChampTexte id="cmp-par-seuil" libelle="Éléments minimum pour une synthèse" valeur=seuil genre="number" erreur=err_seuil
                aide="De 1 à 10." inputmode="numeric"/>
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get() || fige.get())
                on_click=envoyer>
                "Enregistrer le réglage"
            </Bouton>
        </section>
    }
}
