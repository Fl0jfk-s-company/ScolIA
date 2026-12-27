//! Formulaires, moteur du socle 18 (lots FO2 et FO3) : `/web/frm`.
//!
//! - **Personnels** (`formulaires.creer`, `formulaires.gerer`, `formulaires.valider`) : liste, création (vierge ou depuis un
//!   modèle prêt), réglages, sections et questions, conditions d'affichage, audience en lignes avec aperçu en nombres,
//!   publication ou soumission à validation, validation et refus motivé, nouvelle version, duplication, clôture,
//!   réouverture, archivage, suppression d'un brouillon.
//! - **Familles et élèves** : liste « à traiter » et réponse (voir `reponse.rs`).
//!
//! L'écran n'ajoute aucune règle : droits, portée de l'audience, seuil de validation, sensibilité, conditions sans boucle,
//! figement des versions et répondant sont ceux du serveur. L'ancien écran `/web/formulaires` (consentements) reste en
//! service jusqu'au retrait de l'ancien module (lot FO13).

mod construction;
mod desaccords;
pub mod modele;
mod renouvellement;
mod reponse;
pub(crate) mod resultats;

pub use desaccords::PageDesaccords;
pub use renouvellement::{PageCampagne, PageRenouvellement};
pub use reponse::{PageFrmARepondre, PageFrmRepondre};
pub use resultats::{
    PageFrmRepondreAnonyme, PageFrmResultats, PageFrmResultatsPublie, PageFrmResultatsPublies,
};

use ent_types::frm::{FrmFormulaireDto, FrmModeleDto, ReglagesFrmBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use construction::{Audience, Structure};
use modele::{
    composer_formulaire, date_affichee, date_saisie, gestes, instant_depuis_date, libelle_nature,
    libelle_statut, libelle_unite, options_relances, options_unites, phrase_publication,
    ton_statut, SaisieFormulaire,
};

/// Adresse de la fiche d'un formulaire.
pub fn adresse_fiche(id: Uuid) -> String {
    format!("{}/{id}", navigation::FORMULAIRES_FRM)
}

#[component]
pub fn PageFrm() -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(|| async { session::client().frm_lister().await });
    let modeles = LocalResource::new(|| async { session::client().frm_modeles().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Formulaires"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Formulaires".to_string()
            sous_titre="Créez un formulaire, choisissez ses destinataires, puis publiez-le. Les familles répondent depuis leur espace.".to_string()
        >
            <LienBouton href=format!("{}/a-repondre", navigation::FORMULAIRES_FRM) variante=Variante::Secondaire>
                "Formulaires à traiter"
            </LienBouton>
            <LienBouton href=format!("{}/renouvellement", navigation::FORMULAIRES_FRM) variante=Variante::Secondaire>
                "Renouvellement de rentrée"
            </LienBouton>
            {move || moteur.get().a("autorisations.gerer").then(|| view! {
                <LienBouton href=format!("{}/campagne", navigation::FORMULAIRES_FRM) variante=Variante::Secondaire>
                    "Campagne de rentrée"
                </LienBouton>
            })}
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().a("formulaires.creer").then(|| view! {
            <CreerFormulaire ecriture=ecriture modeles=modeles/>
        })}
        <section class="ra-section" aria-labelledby="frm-liste">
            <h2 id="frm-liste" class="vs-section-titre">"Mes formulaires"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des formulaires…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun formulaire" message="Aucun formulaire n'a encore été créé."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|f| view! { <LigneFormulaire f=f/> }).collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneFormulaire(f: FrmFormulaireDto) -> impl IntoView {
    let href = adresse_fiche(f.id);
    let version = f
        .version_publiee
        .map(|v| format!(" · version {v} publiée"))
        .unwrap_or_default();
    let brouillon = (f.brouillon && f.statut != "brouillon").then_some(" · modification en cours");
    view! {
        <li class="jvs-ligne">
            <div>
                <a href=href><strong>{f.titre.clone()}</strong></a>
                <span class="texte-attenue">
                    {format!(" · {}{}{}", libelle_nature(&f.nature), version, brouillon.unwrap_or(""))}
                </span>
                <p class="texte-attenue">
                    {format!(
                        "{} · échéance {}",
                        libelle_unite(&f.unite),
                        date_affichee(f.echeance)
                    )}
                </p>
            </div>
            <Badge libelle=libelle_statut(&f.statut) ton=ton_statut(&f.statut)/>
        </li>
    }
}

#[component]
fn CreerFormulaire(
    ecriture: Ecriture,
    modeles: LocalResource<Result<Vec<FrmModeleDto>, ApiError>>,
) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let nature = RwSignal::new("collecte".to_string());
    let unite = RwSignal::new("eleve_un_titulaire".to_string());
    let confidentialite = RwSignal::new("nominatif".to_string());
    let ouverture = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let relances = RwSignal::new("j7_j3_j1".to_string());
    let erreur = RwSignal::new(None::<String>);
    let navigate = use_navigate();
    let navigate_modele = navigate.clone();
    view! {
        <section class="ra-section" aria-labelledby="frm-creer">
            <h2 id="frm-creer" class="vs-section-titre">"Nouveau formulaire"</h2>
            <form
                on:submit=move |ev| {
                    ev.prevent_default();
                    let s = SaisieFormulaire {
                        titre: titre.get_untracked(),
                        description: description.get_untracked(),
                        nature: nature.get_untracked(),
                        unite: unite.get_untracked(),
                        confidentialite: confidentialite.get_untracked(),
                        ouverture: ouverture.get_untracked(),
                        echeance: echeance.get_untracked(),
                        relances: relances.get_untracked(),
                    };
                    match composer_formulaire(&s) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(body) => {
                            erreur.set(None);
                            let navigate = navigate.clone();
                            ecriture.lancer(async move {
                                let f = session::client().frm_creer(&body).await?;
                                navigate(&adresse_fiche(f.id), Default::default());
                                Ok("Brouillon créé : ajoutez ses questions et ses destinataires.".to_string())
                            });
                        }
                    }
                }
            >
                <ChampTexte id="frm-titre" libelle="Titre" valeur=titre requis=true/>
                <ZoneTexte id="frm-description" libelle="Description (facultative)" valeur=description/>
                <Selection
                    id="frm-nature"
                    libelle="Nature"
                    valeur=nature
                    options=vec![
                        ("information".to_string(), libelle_nature("information").to_string()),
                        ("collecte".to_string(), libelle_nature("collecte").to_string()),
                    ]
                    aide="Une question d'accord rend le formulaire « information et accords » ; elle vient d'un modèle prêt.".to_string()
                />
                <Selection
                    id="frm-unite"
                    libelle="Qui répond ?"
                    valeur=unite
                    options=options_unites()
                />
                <Selection
                    id="frm-confidentialite"
                    libelle="Confidentialité"
                    valeur=confidentialite
                    options=vec![
                        ("nominatif".to_string(), "Nominatif".to_string()),
                        ("confidentiel".to_string(), "Confidentiel (réservé à un destinataire)".to_string()),
                        ("anonyme".to_string(), "Sondage anonyme (collecte ; une réponse par personne ou par élève)".to_string()),
                    ]
                />
                <ChampTexte id="frm-ouverture" libelle="Ouverture" valeur=ouverture genre="date"/>
                <ChampTexte id="frm-echeance" libelle="Échéance" valeur=echeance genre="date"/>
                <Selection
                    id="frm-relances"
                    libelle="Relances"
                    valeur=relances
                    options=options_relances()
                    aide="Le réglage est enregistré ; les relances automatiques ne sont pas encore envoyées.".to_string()
                />
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                    "Créer le brouillon"
                </Bouton>
            </form>
            <h3 class="vs-section-titre">"Ou partir d'un modèle prêt"</h3>
            {move || match modeles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des modèles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) => {
                    let navigate = navigate_modele.clone();
                    view! {
                        <ul class="jvs-liste">
                            {l.into_iter().map(|m| {
                                let code = m.code.clone();
                                let accessible = format!("Créer un formulaire depuis le modèle {}", m.titre);
                                let navigate = navigate.clone();
                                view! {
                                    <li class="jvs-ligne">
                                        <div>
                                            <strong>{m.titre.clone()}</strong>
                                            <p class="texte-attenue">{m.description.clone()}</p>
                                        </div>
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                            en_cours=ecriture.en_cours libelle_accessible=accessible
                                            on_click=Callback::new(move |_| {
                                                let (code, navigate) = (code.clone(), navigate.clone());
                                                ecriture.lancer(async move {
                                                    let f = session::client().frm_depuis_modele(&code, None).await?;
                                                    navigate(&adresse_fiche(f.id), Default::default());
                                                    Ok("Brouillon créé depuis le modèle.".to_string())
                                                });
                                            })>"Utiliser"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }
                    .into_any()
                }
            }}
        </section>
    }
}

/// Fiche d'un formulaire : réglages, structure, audience et cycle de vie.
#[component]
pub fn PageFrmFormulaire() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let formulaire = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().frm_lire(id).await,
                None => Err(ApiError::Introuvable(
                    "identifiant de formulaire invalide".into(),
                )),
            }
        }
    });
    let structure = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().frm_structure(id).await,
                None => Err(ApiError::Introuvable(
                    "identifiant de formulaire invalide".into(),
                )),
            }
        }
    });
    let apercu = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().frm_apercu_audience(id).await,
                None => Err(ApiError::Introuvable(
                    "identifiant de formulaire invalide".into(),
                )),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        formulaire.refetch();
        structure.refetch();
        apercu.refetch();
    }));
    view! {
        <Title text="Formulaire"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=navigation::FORMULAIRES_FRM>"Formulaires"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Fiche"</span>
        </nav>
        <RetourEcriture ecriture=ecriture/>
        {move || match formulaire.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du formulaire…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| formulaire.refetch())/>
            }
            .into_any(),
            Some(Ok(f)) => view! {
                <FicheFormulaire f=f structure=structure apercu=apercu ecriture=ecriture/>
            }
            .into_any(),
        }}
    }
}

#[component]
fn FicheFormulaire(
    f: FrmFormulaireDto,
    structure: LocalResource<Result<ent_types::frm::FrmStructureDto, ApiError>>,
    apercu: LocalResource<Result<ent_types::frm::ApercuAudienceFrm, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let peut_valider = moteur.get_untracked().a("formulaires.valider");
    let g = gestes(&f, peut_valider);
    let id = f.id;
    let statut = f.statut.clone();
    let avec_resultats = f.version_publiee.is_some();
    view! {
        <EnTetePage
            surtitre="Formulaire".to_string()
            titre=f.titre.clone()
            sous_titre=format!(
                "{} · {} · échéance {}",
                libelle_nature(&f.nature),
                libelle_unite(&f.unite),
                date_affichee(f.echeance)
            )
        >
            <Badge libelle=libelle_statut(&statut) ton=ton_statut(&statut)/>
        </EnTetePage>
        {f.description.clone().map(|d| view! { <p>{d}</p> })}
        {f.version_publiee.map(|v| view! {
            <p class="texte-attenue">{format!("Version {v} publiée.")}</p>
        })}
        {g.modifier.then(|| view! { <Reglages f=f.clone() ecriture=ecriture/> })}
        <Structure id=id modifiable=g.modifier structure=structure ecriture=ecriture/>
        <Audience id=id modifiable=g.modifier apercu=apercu ecriture=ecriture/>
        <CycleDeVie f=f g=g ecriture=ecriture apercu=apercu/>
        {avec_resultats.then(|| view! {
            <p>
                <a href=format!("{}/{}/resultats", navigation::FORMULAIRES_FRM, id)>"Voir les résultats"</a>
            </p>
        })}
    }
}

#[component]
fn Reglages(f: FrmFormulaireDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.id;
    let titre = RwSignal::new(f.titre.clone());
    let description = RwSignal::new(f.description.clone().unwrap_or_default());
    let ouverture = RwSignal::new(date_saisie(f.ouverture));
    let echeance = RwSignal::new(date_saisie(f.echeance));
    let relances = RwSignal::new(f.relances.clone());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section class="ra-section" aria-labelledby="frm-reglages">
            <h2 id="frm-reglages" class="vs-section-titre">"Réglages"</h2>
            <form
                on:submit=move |ev| {
                    ev.prevent_default();
                    let t = titre.get_untracked();
                    if t.trim().is_empty() {
                        erreur.set(Some("Le titre est obligatoire.".into()));
                        return;
                    }
                    let (o, e) = (
                        instant_depuis_date(&ouverture.get_untracked(), false),
                        instant_depuis_date(&echeance.get_untracked(), true),
                    );
                    match (o, e) {
                        (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
                        (Ok(o), Ok(e)) => {
                            if let (Some(o), Some(e)) = (o, e) {
                                if e <= o {
                                    erreur.set(Some("L'échéance doit suivre l'ouverture.".into()));
                                    return;
                                }
                            }
                            erreur.set(None);
                            let body = ReglagesFrmBody {
                                titre: Some(t.trim().to_string()),
                                description: Some(description.get_untracked().trim().to_string()),
                                ouverture: o,
                                echeance: e,
                                relances: Some(relances.get_untracked()),
                            };
                            ecriture.lancer(async move {
                                session::client().frm_regler(id, &body).await?;
                                Ok("Réglages enregistrés.".to_string())
                            });
                        }
                    }
                }
            >
                <ChampTexte id="frm-r-titre" libelle="Titre" valeur=titre requis=true/>
                <ZoneTexte id="frm-r-description" libelle="Description" valeur=description/>
                <ChampTexte id="frm-r-ouverture" libelle="Ouverture" valeur=ouverture genre="date"/>
                <ChampTexte id="frm-r-echeance" libelle="Échéance" valeur=echeance genre="date"
                    aide="Après la publication, l'échéance peut être prolongée, jamais raccourcie.".to_string()/>
                <Selection
                    id="frm-r-relances"
                    libelle="Relances"
                    valeur=relances
                    options=options_relances()
                />
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                    "Enregistrer les réglages"
                </Bouton>
            </form>
        </section>
    }
}

/// Publication, validation et cycle de vie. Le serveur décide de chaque transition.
#[component]
fn CycleDeVie(
    f: FrmFormulaireDto,
    g: modele::Gestes,
    ecriture: Ecriture,
    apercu: LocalResource<Result<ent_types::frm::ApercuAudienceFrm, ApiError>>,
) -> impl IntoView {
    let id = f.id;
    let changement = RwSignal::new("fond".to_string());
    let motif = RwSignal::new(String::new());
    let confirme_suppression = RwSignal::new(false);
    let navigate = use_navigate();
    let cycle = move |geste: &'static str, message: &'static str| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client().frm_cycle(id, geste).await?;
                Ok(message.to_string())
            });
        })
    };
    view! {
        <section class="ra-section" aria-labelledby="frm-cycle">
            <h2 id="frm-cycle" class="vs-section-titre">"Publication et suivi"</h2>
            {g.publier.then(|| view! {
                <div>
                    {g.qualifier_changement.then(|| view! {
                        <Selection
                            id="frm-changement"
                            libelle="Nature du changement"
                            valeur=changement
                            options=vec![
                                ("fond".to_string(), "Fond : les réponses déjà données sont à reconfirmer".to_string()),
                                ("forme".to_string(), "Forme : mise en page ou formulation, sans changer le sens".to_string()),
                            ]
                            aide="Le serveur refuse « forme » si l'ossature des questions a changé.".to_string()
                        />
                    })}
                    {move || apercu.get().and_then(|r| r.ok()).filter(|a| a.validation_requise).map(|_| view! {
                        <p class="texte-attenue">
                            "Large audience : la publication sera soumise à la validation d'une autre personne."
                        </p>
                    })}
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let ch = g.qualifier_changement.then(|| changement.get_untracked());
                            ecriture.lancer(async move {
                                let b = session::client().frm_publier(id, ch).await?;
                                Ok(phrase_publication(&b.statut, b.version_numero, b.cibles))
                            });
                        })>"Publier"</Bouton>
                </div>
            })}
            {g.retirer_validation.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().frm_retirer_validation(id).await?;
                            Ok("Formulaire repris : il redevient un brouillon.".to_string())
                        });
                    })>"Reprendre le formulaire"</Bouton>
            })}
            {g.valider.then(|| view! {
                <div>
                    <p class="texte-attenue">"Vous ne pouvez pas valider un formulaire dont vous êtes l'auteur ou le co-auteur."</p>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let b = session::client().frm_valider(id, None).await?;
                                Ok(phrase_publication(&b.statut, b.version_numero, b.cibles))
                            });
                        })>"Valider et publier"</Bouton>
                    <ZoneTexte id="frm-motif" libelle="Motif du refus" valeur=motif/>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            if m.trim().is_empty() {
                                ecriture.erreur.set(Some("Indiquez le motif du refus.".into()));
                                return;
                            }
                            ecriture.lancer(async move {
                                session::client().frm_refuser_validation(id, m.trim()).await?;
                                Ok("Validation refusée : le formulaire retourne à son auteur.".to_string())
                            });
                        })>"Refuser la validation"</Bouton>
                </div>
            })}
            <div class="ra-actions">
                {g.nouvelle_version.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let v = session::client().frm_nouvelle_version(id).await?;
                                Ok(format!("Version {} créée en brouillon.", v.numero))
                            });
                        })>"Modifier (nouvelle version)"</Bouton>
                })}
                {g.clore.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=cycle("clore", "Formulaire clos : plus de réponse possible.")>"Clore"</Bouton>
                })}
                {g.rouvrir.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=cycle("rouvrir", "Formulaire rouvert.")>"Rouvrir"</Bouton>
                })}
                {g.dupliquer.then(|| {
                    let navigate = navigate.clone();
                    view! {
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                let navigate = navigate.clone();
                                ecriture.lancer(async move {
                                    let c = session::client().frm_dupliquer(id).await?;
                                    navigate(&adresse_fiche(c.id), Default::default());
                                    Ok("Copie créée en brouillon.".to_string())
                                });
                            })>"Dupliquer"</Bouton>
                    }
                })}
                {g.archiver.then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                        on_click=cycle("archiver", "Formulaire archivé (définitif).")>"Archiver"</Bouton>
                })}
            </div>
            {g.supprimer.then(|| {
                let navigate = navigate.clone();
                view! {
                    <div>
                        <ent_web_ui::Case id="frm-suppr" libelle="Je confirme : supprimer ce brouillon jamais publié" coche=confirme_suppression/>
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                            desactive=Signal::derive(move || !confirme_suppression.get())
                            on_click=Callback::new(move |_| {
                                let navigate = navigate.clone();
                                ecriture.lancer(async move {
                                    session::client().frm_supprimer(id).await?;
                                    navigate(navigation::FORMULAIRES_FRM, Default::default());
                                    Ok("Brouillon supprimé.".to_string())
                                });
                            })>"Supprimer le brouillon"</Bouton>
                    </div>
                }
            })}
        </section>
    }
}
