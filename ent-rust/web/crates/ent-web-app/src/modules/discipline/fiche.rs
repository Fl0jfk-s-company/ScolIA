//! Fiche d'un incident (`/web/discipline/incidents/:id`) : faits, personnes et suites, texte famille, rapports,
//! pièces, prise en charge, clôture, classement, fusion.
//!
//! Le déclarant sans droit de traitement reçoit du serveur une vue réduite (`vue_declarant`) : ses propres saisies,
//! sans suites, ni textes famille, ni rapports des autres (R-DS21, R-DS27) ; l'écran n'ajoute rien à ce que le
//! serveur envoie et ne propose aucune action de traitement dans ce cas.

use ent_web_api::discipline_types::{ImpliqueDto, IncidentDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    ajouter_personne, attend_une_suite, corps_suite, est_ouvert, libelle_etat, libelle_gravite,
    libelle_lieu, libelle_piece, libelle_precision, libelle_role, libelle_suite,
    motif_classement_recevable, suites_proposees, texte_famille_recevable, CiblePersonne,
    PersonneSaisie, ROLES, TEXTE_FAMILLE_MAX,
};
use super::{ton, ton_etat};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageIncident() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let fiche = LocalResource::new(move || {
        let _ = version.get();
        async move {
            match id() {
                Some(i) => session::client().discipline_incident(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Incident"/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de l'incident…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Incident introuvable" message="Il n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href="/web/discipline" variante=Variante::Secondaire>"Retour à la file"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
            }.into_any(),
            Some(Ok(i)) => view! { <Fiche i=i version=version/> }.into_any(),
        }}
    }
}

fn vide_si_blanc(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

#[component]
fn Fiche(i: IncidentDto, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|n| *n += 1)));
    let id = i.id;
    let ouvert = est_ouvert(&i.etat);
    let reduite = i.vue_declarant;
    let traite = move || !reduite && moteur.get().a("discipline.incidents.traiter");
    let sans_suite = i
        .impliques
        .iter()
        .filter(|p| p.actif && attend_une_suite(&p.role) && p.suite.is_none())
        .count();
    let a_prendre = i.etat == "declare";
    let en_charge = i.etat == "pris_en_charge";
    let ferme_classer = RwSignal::new(false);
    let ferme_clore = RwSignal::new(false);

    let prendre = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_prendre_en_charge(id)
                .await
                .map(|_| "Incident pris en charge.".to_string())
        });
    };
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_clore_incident(id)
                .await
                .map(|_| "Incident clos.".to_string())
        });
    });

    view! {
        <Title text=format!("Incident {}", i.numero)/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre=format!("Incident {}", i.numero)
            sous_titre=format!(
                "Survenu le {} ({}) · {}",
                date_heure_paris(i.survenu_le),
                libelle_precision(&i.precision).to_lowercase(),
                libelle_lieu(&i.lieu_type)
            )
        >
            <LienBouton href=if reduite { "/web/discipline/declarer" } else { "/web/discipline" } variante=Variante::Secondaire>
                "Retour"
            </LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <p class="dis-badges">
            <Badge libelle=libelle_etat(&i.etat).to_string() ton=ton_etat(&i.etat)/>
            " "<Badge libelle=format!("Gravité {}", libelle_gravite(&i.gravite).to_lowercase()) ton=ton(&i.gravite)/>
            {i.categories.iter().map(|c| view! {
                " "<Badge libelle=c.libelle.clone() ton=if c.engagement_obligatoire { TonEtat::Mal } else { TonEtat::Neutre }/>
            }).collect_view()}
        </p>
        {reduite.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Vous voyez votre déclaration".to_string()>
                <p>"Les suites données ne sont pas communiquées au déclarant : l'état du traitement suffit."</p>
            </Alerte>
        })}
        {i.fait_constate.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Fait constaté hors de vos cours".to_string()/>
        })}
        {i.fusionne_dans.map(|autre| view! {
            <Alerte niveau=Niveau::Info titre="Cet incident a été rattaché à un autre".to_string()>
                <p><a href=super::modele::lien_fiche(autre)>"Ouvrir l'incident qui le remplace"</a></p>
            </Alerte>
        })}
        {i.classement_motif.clone().map(|m| view! {
            <Alerte niveau=Niveau::Info titre="Classé sans suite".to_string()><p>{m}</p></Alerte>
        })}

        <section class="classe-section" aria-labelledby="dis-f-faits">
            <h2 id="dis-f-faits">"Les faits"</h2>
            <p class="dis-texte">{i.faits_internes.clone()}</p>
            {i.lieu_texte.clone().map(|l| view! { <p class="texte-attenue">"Lieu : "{l}</p> })}
            {i.mesures_immediates.clone().map(|m| view! {
                <h3>"Mesures déjà prises"</h3>
                <p class="dis-texte">{m}</p>
            })}
            <p class="texte-attenue">"Texte interne : il n'est jamais montré aux familles."</p>
        </section>

        <section class="classe-section" aria-labelledby="dis-f-pers">
            <h2 id="dis-f-pers">"Personnes concernées"</h2>
            {move || (traite() && ouvert && sans_suite > 0).then(|| view! {
                <Alerte niveau=Niveau::Avertissement
                    titre=format!("{sans_suite} élève(s) attendent encore une suite : l'incident ne peut être clos avant.")/>
            })}
            <ul class="dis-personnes" aria-label="Personnes concernées">
                {i.impliques.iter().cloned().map(|p| view! {
                    <LigneImplique p=p ouvert=ouvert reduite=reduite ecriture=ecriture/>
                }).collect_view()}
            </ul>
            {move || (traite() && ouvert).then(|| view! { <AjoutPersonne id=id ecriture=ecriture/> })}
        </section>

        {(!reduite).then(|| {
            let impliques = i.impliques.clone();
            view! {
                <TextesFamille i=i.clone() impliques=impliques ouvert=ouvert ecriture=ecriture/>
                <section class="classe-section" aria-labelledby="dis-f-rap">
                    <h2 id="dis-f-rap">"Rapports et pièces"</h2>
                    {if i.rapports.is_empty() && i.pieces.is_empty() {
                        view! { <p class="texte-attenue">"Aucun rapport ni pièce."</p> }.into_any()
                    } else {
                        view! {
                            <ul>
                                {i.rapports.iter().map(|r| {
                                    let etat = match (&r.rendu_le, &r.texte) {
                                        (Some(le), Some(t)) => format!("rendu le {} : {t}", date_heure_paris(*le)),
                                        (Some(le), None) => format!("rendu le {}", date_heure_paris(*le)),
                                        _ => format!("attendu pour le {}", r.echeance.format("%d/%m/%Y")),
                                    };
                                    view! { <li>"Rapport "{etat}</li> }
                                }).collect_view()}
                                {i.pieces.iter().map(|p| view! {
                                    <li>
                                        {libelle_piece(&p.nature)}
                                        {p.gele.then_some(" (gelée : preuve conservée en l'état)")}
                                        {format!(" — déposée le {}", date_heure_paris(p.cree_le))}
                                    </li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </section>
            }
        })}

        {move || (traite() && (a_prendre || en_charge)).then(|| view! {
            <section class="classe-section" aria-labelledby="dis-f-actions">
                <h2 id="dis-f-actions">"Traitement"</h2>
                <div class="dis-actions">
                    {a_prendre.then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(prendre)>"Prendre en charge"</Bouton>
                    })}
                    {en_charge.then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| ferme_clore.set(true))>"Clore l'incident"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ferme_classer.set(true))>
                        "Classer sans suite"
                    </Bouton>
                </div>
                <Confirmation ouvert=ferme_clore id="dis-clore".to_string() titre="Clore l'incident ?".to_string()
                    message="La clôture est refusée tant qu'un élève concerné n'a pas sa suite. Une fois clos, l'incident reste consultable.".to_string()
                    libelle_confirmer="Clore".to_string() on_confirmer=clore/>
                <ClasserSansSuite id=id ouvert=ferme_classer ecriture=ecriture/>
                <Fusion id=id ecriture=ecriture/>
            </section>
        })}
    }
}

#[component]
fn LigneImplique(p: ImpliqueDto, ouvert: bool, reduite: bool, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let traite = move || !reduite && moteur.get().a("discipline.incidents.traiter");
    let id = p.id;
    let actif = p.actif;
    let role = p.role.clone();
    let propositions = suites_proposees(&role);
    let nature = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let nouveau_role = RwSignal::new(String::new());
    let decider = move |_| match corps_suite(&nature.get(), &motif.get()) {
        Ok(b) => ecriture.lancer(async move {
            session::client()
                .discipline_decider_suite(id, &b)
                .await
                .map(|_| "Suite enregistrée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let requalifier = move |_| {
        let r = vide_si_blanc(nouveau_role.get());
        ecriture.lancer(async move {
            session::client()
                .discipline_clore_role(id, r.as_deref())
                .await
                .map(|_| "Rôle clos.".to_string())
        });
    };
    let designation = p.designation.clone();
    let suite_texte = p.suite.as_ref().map(|s| {
        let base = format!("Suite : {}", libelle_suite(&s.nature));
        match &s.motif {
            Some(m) => format!("{base} — {m}"),
            None => base,
        }
    });
    let decidable = actif && attend_une_suite(&role);
    let options_suite: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir la suite…".to_string()))
            .chain(
                propositions
                    .iter()
                    .map(|(c, l)| (c.to_string(), l.to_string())),
            )
            .collect();
    let options_role: Vec<(String, String)> =
        std::iter::once((String::new(), "Retirer de l'incident".to_string()))
            .chain(
                ROLES
                    .iter()
                    .filter(|(c, _)| *c != role)
                    .map(|(c, l)| (c.to_string(), format!("Requalifier en : {l}"))),
            )
            .collect();
    let etiquette = format!("Suite pour {designation}");
    let etiquette_role = format!("Changer le rôle de {designation}");
    view! {
        <li class="dis-personne">
            <p>
                <strong>{designation.clone()}</strong>" — "{libelle_role(&role)}
                {(!actif).then(|| view! { " "<Badge libelle="Rôle clos".to_string()/> })}
                {p.temoin_anonyme_familles.then(|| view! {
                    " "<Badge libelle="Anonyme pour les familles".to_string() ton=TonEtat::Info/>
                })}
            </p>
            {suite_texte.map(|t| view! { <p>{t}</p> })}
            {p.eleve_id.map(|e| view! { <crate::modules::suivi_protection::LienPreoccupation origine="discipline" eleve_id=e reference=p.id discret=true/> })}
            {move || (traite() && ouvert && decidable).then(|| {
                let options_suite = options_suite.clone();
                view! {
                    <div class="dis-ligne">
                        <Selection id=format!("dis-suite-{id}") libelle=etiquette.clone() valeur=nature options=options_suite/>
                        <ChampTexte id=format!("dis-suite-motif-{id}") libelle="Motif (facultatif)".to_string() valeur=motif/>
                        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(decider)>"Enregistrer la suite"</Bouton>
                    </div>
                }
            })}
            {move || (traite() && ouvert && actif).then(|| {
                let options_role = options_role.clone();
                view! {
                    <div class="dis-ligne">
                        <Selection id=format!("dis-role-{id}") libelle=etiquette_role.clone() valeur=nouveau_role options=options_role/>
                        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(requalifier)>"Appliquer"</Bouton>
                    </div>
                }
            })}
        </li>
    }
}

#[component]
fn AjoutPersonne(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let role = RwSignal::new("implique".to_string());
    let externe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |cible: CiblePersonne| {
        // Contrôle local identique à la déclaration ; le serveur refuse aussi un doublon.
        let mut liste: Vec<PersonneSaisie> = Vec::new();
        if let Err(m) = ajouter_personne(&mut liste, 1, cible, &role.get_untracked()) {
            erreur.set(Some(m.to_string()));
            return;
        }
        erreur.set(None);
        let p = liste.remove(0);
        let corps = ent_web_api::discipline_types::PersonneDeclareeBody {
            eleve_id: match &p.cible {
                CiblePersonne::Eleve(e, _) => Some(*e),
                CiblePersonne::Externe(_) => None,
            },
            personne_id: None,
            externe: match &p.cible {
                CiblePersonne::Externe(t) => Some(t.trim().to_string()),
                CiblePersonne::Eleve(..) => None,
            },
            role: p.role.clone(),
            anonymat_motif: None,
        };
        ecriture.lancer(async move {
            session::client()
                .discipline_ajouter_personne(id, &corps)
                .await
                .map(|_| "Personne ajoutée à l'incident.".to_string())
        });
    };
    let ajouter_eleve = ajouter;
    let ajouter_externe = ajouter;
    view! {
        <h3>"Ajouter une personne"</h3>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Selection id="dis-ajout-role".to_string() libelle="Rôle".to_string() valeur=role
            options=ROLES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
        <RechercheEleve id="dis-ajout-eleve".to_string() libelle="Chercher un élève".to_string()
            action="Ajouter l'élève".to_string()
            on_choisir=Callback::new(move |(e, l): (Uuid, String)| ajouter_eleve(CiblePersonne::Eleve(e, l)))/>
        <div class="dis-ligne">
            <ChampTexte id="dis-ajout-externe".to_string() libelle="Personne extérieure".to_string() valeur=externe/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ajouter_externe(CiblePersonne::Externe(externe.get_untracked()));
                externe.set(String::new());
            })>"Ajouter"</Bouton>
        </div>
    }
}

#[component]
fn TextesFamille(
    i: IncidentDto,
    impliques: Vec<ImpliqueDto>,
    ouvert: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = i.id;
    let texte = RwSignal::new(String::new());
    let cible = RwSignal::new(String::new());
    let options: Vec<(String, String)> = std::iter::once((
        String::new(),
        "Texte commun aux familles de l'incident".to_string(),
    ))
    .chain(
        impliques
            .iter()
            .filter(|p| p.actif && attend_une_suite(&p.role) && p.eleve_id.is_some())
            .map(|p| (p.id.to_string(), format!("Famille de {}", p.designation))),
    )
    .collect();
    let envoyer = move |_| {
        if let Err(m) = texte_famille_recevable(&texte.get()) {
            ecriture.erreur.set(Some(m.to_string()));
            return;
        }
        let t = texte.get().trim().to_string();
        let implique = Uuid::parse_str(&cible.get()).ok();
        ecriture.lancer(async move {
            session::client()
                .discipline_texte_famille(id, implique, &t)
                .await
                .map(|_| {
                    texte.set(String::new());
                    "Texte pour les familles enregistré.".to_string()
                })
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="dis-f-fam">
            <h2 id="dis-f-fam">"Ce que les familles voient"</h2>
            <p class="texte-attenue">
                "Un texte rédigé et validé, jamais le récit interne. Il ne cite aucun autre élève ni donnée de santé."
            </p>
            {if i.textes_famille.is_empty() {
                view! { <p class="texte-attenue">"Aucun texte rédigé pour l'instant : les familles ne voient que l'état."</p> }.into_any()
            } else {
                view! {
                    <ul>
                        {i.textes_famille.iter().map(|t| {
                            let pour = t.implique_id
                                .and_then(|x| impliques.iter().find(|p| p.id == x))
                                .map(|p| format!("Famille de {}", p.designation))
                                .unwrap_or_else(|| "Texte commun".to_string());
                            view! {
                                <li>
                                    <strong>{pour}</strong>
                                    {format!(" (version {}, validé le {})", t.version, date_heure_paris(t.valide_le))}
                                    <p class="dis-texte">{t.texte.clone()}</p>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {move || (moteur.get().a("discipline.incidents.traiter") && ouvert).then(|| {
                let options = options.clone();
                view! {
                    <Selection id="dis-fam-cible".to_string() libelle="Pour".to_string() valeur=cible options=options/>
                    <ZoneTexte id="dis-fam-texte".to_string() libelle="Nouveau texte".to_string() valeur=texte
                        aide=format!("{TEXTE_FAMILLE_MAX} caractères au plus. Un nouveau texte remplace le précédent (l'ancien reste dans l'historique).")/>
                    <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(envoyer)>"Valider le texte"</Bouton>
                }
            })}
        </section>
    }
}

#[component]
fn ClasserSansSuite(id: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let confirmer = Callback::new(move |_| {
        if let Err(m) = motif_classement_recevable(&motif.get()) {
            ecriture.erreur.set(Some(m.to_string()));
            return;
        }
        let m = motif.get().trim().to_string();
        ecriture.lancer(async move {
            session::client()
                .discipline_classer(id, &m)
                .await
                .map(|_| "Incident classé sans suite.".to_string())
        });
    });
    view! {
        <ent_web_ui::Dialogue ouvert=ouvert titre="Classer sans suite".to_string() id="dis-classer".to_string()>
            <p>"Le motif est conservé avec l'incident."</p>
            <ZoneTexte id="dis-classer-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| {
                    if motif_classement_recevable(&motif.get()).is_ok() {
                        ouvert.set(false);
                    }
                    confirmer.run(());
                })>"Classer"</Bouton>
            </div>
        </ent_web_ui::Dialogue>
    }
}

/// Rattacher un doublon à un autre incident ouvert de la file.
#[component]
fn Fusion(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let cible = RwSignal::new(String::new());
    let file = LocalResource::new(|| async { session::client().discipline_file().await });
    let fusionner = move |_| match Uuid::parse_str(&cible.get()) {
        Ok(dans) => ecriture.lancer(async move {
            session::client()
                .discipline_fusionner(id, dans)
                .await
                .map(|_| "Incident rattaché à l'autre.".to_string())
        }),
        Err(_) => ecriture
            .erreur
            .set(Some("Choisissez l'incident qui absorbe celui-ci.".into())),
    };
    view! {
        <div class="dis-fusion">
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>
                "C'est un doublon d'un autre incident"
            </Bouton>
            {move || ouverte.get().then(|| match file.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des incidents ouverts…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir l'incident…".to_string()))
                        .chain(l.iter().filter(|x| x.id != id && est_ouvert(&x.etat)).map(|x| {
                            (x.id.to_string(), format!("{} — {}", x.numero, date_heure_paris(x.survenu_le)))
                        }))
                        .collect();
                    view! {
                        <Selection id="dis-fusion-cible".to_string() libelle="Incident qui absorbe celui-ci".to_string()
                            valeur=cible options=options
                            aide="Les personnes encore actives de celui-ci sont ajoutées à l'autre, et celui-ci est marqué comme rattaché.".to_string()/>
                        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(fusionner)>"Rattacher"</Bouton>
                    }.into_any()
                }
            })}
        </div>
    }
}
