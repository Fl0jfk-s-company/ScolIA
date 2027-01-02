//! Admissions, inscriptions et réinscriptions (socle 2, lot S2-3 ; D-014).
//!
//! Écrans :
//! - `/web/preinscription` et `/web/invitation` (publics, `famille.rs`) ;
//! - `/web/inscriptions` (personnel) : campagnes, dossiers, instruction (pièces, étapes,
//!   commentaires, relance), décision et validation ;
//! - `/web/reinscription` (responsables connectés) : confirmer la réinscription ou
//!   annoncer un départ.
//!
//! Routes d'`ent-api` : `/inscriptions/*`, `/preinscription/*`. Le serveur décide de tout
//! (droits `inscriptions.gerer` / `inscriptions.decider`, transitions, effets de la
//! validation) ; l'écran n'affiche que les actions annoncées par le dossier.

mod accord;
mod avis;
mod avis_externe;
mod blocage;
mod commission;
mod contacts;
mod contrat;
mod decision_famille;
mod decisions;
mod departs;
mod dossier_transmis;
mod effacement;
mod effectifs;
mod famille;
mod frais;
mod importation;
mod invitations;
mod lot;
pub mod modele;
pub mod modele_commission;
pub mod modele_decisions;
pub mod modele_pieces;
mod non_presentes;
pub(crate) mod pieces;
mod recours;
mod reglages;
mod regles_pieces;
mod sessions_tests;
mod site;
mod validation;

pub use accord::PageAccord;
pub use avis_externe::PageAvisExterne;
pub use commission::PageCommissions;
pub use contacts::PageContacts;
pub use decisions::PagePropositions;
pub use dossier_transmis::PageDossierTransmis;
pub use effectifs::PageEffectifsPrevisionnels;
pub use famille::{PageInvitation, PagePreinscription};
pub use reglages::PageReglagesInscriptions;
pub use site::PageSiteInscription;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use ent_web_api::types_inscriptions::{
    CampagneBody, CampagneDto, CommentaireBody, ConfirmationReinscriptionBody, DepartBody,
    DossierDto, NePasSolliciterBody, PieceDecisionBody, ReglageFormulaireBody, StatutBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage,
    EtatVide, LienBouton, Niveau, Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{reconnexion, session};
use ent_web_api::types_inscriptions_pieces::DepotFichiersBody;
use modele::{
    deja_confirmee, filtrer_dossiers, libelle_nature, libelle_regime, libelle_statut,
    libelle_statut_campagne, niveaux_depuis_texte, peut, piece_a_decider, pieces_depuis_texte,
    preregle_campagne, regles_saisies, site_du_niveau, ton_statut, PROFILS_CAMPAGNE, REGIMES,
};
use modele_pieces::{deposable, etat_fichier};
use pieces::DepotPiece;

/// Message d'échec d'une écriture ; une session perdue ouvre la reconnexion.
fn message_echec(e: ApiError) -> String {
    match e {
        ApiError::NonConnecte => {
            reconnexion::signaler_session_perdue();
            reconnexion::MESSAGE_SESSION_EXPIREE.into()
        }
        autre => autre.message_utilisateur(),
    }
}

// ---------------------------------------------------------------------------
// Personnel : campagnes et instruction
// ---------------------------------------------------------------------------

#[component]
pub fn PageInscriptions() -> impl IntoView {
    let campagnes =
        LocalResource::new(|| async { session::client().campagnes_inscription().await });
    let recharger = Callback::new(move |_| campagnes.refetch());
    let choisie = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Inscriptions"/>
        <EnTetePage titre="Inscriptions" sous_titre="Campagnes d'admission et de réinscription, instruction des dossiers".to_string()>
            <LienBouton href="/web/inscriptions/propositions" variante=Variante::Secondaire>"Places proposées"</LienBouton>
            <LienBouton href="/web/inscriptions/commissions" variante=Variante::Secondaire>"Commissions et liste d'attente"</LienBouton>
            <LienBouton href="/web/inscriptions/contacts" variante=Variante::Secondaire>"Contacts"</LienBouton>
            <LienBouton href="/web/inscriptions/effectifs" variante=Variante::Secondaire>"Prévisions d'effectifs"</LienBouton>
            <LienBouton href="/web/inscriptions/reglages" variante=Variante::Secondaire>"Offres et réglages"</LienBouton>
        </EnTetePage>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <AccesRefuse message="La gestion des inscriptions est réservée aux personnes qui en ont le droit."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(liste)) => {
                let admissions: Vec<Uuid> = liste
                    .iter()
                    .filter(|c| c.nature == "admission")
                    .map(|c| c.id)
                    .collect();
                let affectes: Vec<Uuid> = liste
                    .iter()
                    .filter(|c| c.nature == "affectes" && c.statut != "fermee" && c.statut != "archivee")
                    .map(|c| c.id)
                    .collect();
                view! {
                <ListeCampagnes campagnes=liste choisie=choisie recharger=recharger/>
                <NouvelleCampagne recharger=recharger/>
                {move || choisie.get().filter(|c| affectes.contains(c)).map(|c| view! {
                    <importation::ImportAffectes campagne_id=c recharger=recharger/>
                    <non_presentes::NonPresentes campagne_id=c recharger=recharger/>
                })}
                {move || choisie.get().filter(|c| admissions.contains(c)).map(|c| view! {
                    <sessions_tests::SessionsTests campagne_id=c/>
                })}
                {move || choisie.get().map(|c| view! { <lot::PretsAValider campagne_id=c/> })}
                {move || choisie.get().map(|c| view! { <DossiersCampagne campagne_id=c/> })}
                <lot::RelancesFamilles/>
                <departs::SectionDeparts/>
                <invitations::SectionInvitations/>
                <effacement::EffacementCandidats/>
            }.into_any()},
        }}
    }
}

#[component]
fn ListeCampagnes(
    campagnes: Vec<CampagneDto>,
    choisie: RwSignal<Option<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    // Ouvrir ou fermer une campagne touche les familles : confirmation avant d'agir.
    let confirmer = RwSignal::new(false);
    let cible = RwSignal::new(None::<(Uuid, bool, String)>);
    let appliquer = Callback::new(move |_| {
        let Some((id, ouverte, _)) = cible.get_untracked() else {
            return;
        };
        confirmer.set(false);
        spawn_local(async move {
            let client = session::client();
            let r = if ouverte {
                client
                    .fermer_campagne(id)
                    .await
                    .map(|_| "Campagne fermée.".to_string())
            } else {
                client.ouvrir_campagne(id).await.map(|o| {
                    format!(
                        "Campagne ouverte ({} dossiers préparés).",
                        o.dossiers_prepares
                    )
                })
            };
            match r {
                Ok(m) => {
                    notifications.succes(m);
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    });
    // Champs facultatifs du formulaire des familles, réglés par campagne.
    let formulaire = RwSignal::new(false);
    let regle = RwSignal::new(None::<Uuid>);
    let lieu = RwSignal::new(true);
    let filiere = RwSignal::new(true);
    let enregistrer_formulaire = Callback::new(move |_| {
        let Some(id) = regle.get_untracked() else {
            return;
        };
        formulaire.set(false);
        let b = ReglageFormulaireBody {
            lieu_naissance: lieu.get_untracked(),
            filiere: filiere.get_untracked(),
        };
        spawn_local(async move {
            match session::client().regler_formulaire_campagne(id, &b).await {
                Ok(_) => {
                    notifications.succes("Formulaire des familles enregistré.".to_string());
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    });
    // La copie est un brouillon sans effet sur les familles : pas de confirmation.
    let reprendre = move |id: Uuid| {
        spawn_local(async move {
            match session::client().reprendre_campagne(id).await {
                Ok(c) => {
                    notifications.succes(format!(
                        "Brouillon « {} » créé : relisez les dates avant d'ouvrir.",
                        c.libelle
                    ));
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    };
    let publier = move |id: Uuid, visible: bool| {
        spawn_local(async move {
            match session::client()
                .inscription_publier_sur_le_site(id, visible)
                .await
            {
                Ok(()) => {
                    notifications.succes(if visible {
                        "La campagne apparaît sur la page publique d'inscription (/web/inscription)."
                    } else {
                        "La campagne n'apparaît plus sur la page publique."
                    });
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    };
    // Programmer n'envoie rien tout de suite : l'ouverture a lieu à la date de la campagne.
    let programmer = move |id: Uuid, statut: &'static str| {
        spawn_local(async move {
            match session::client().statut_campagne(id, statut).await {
                Ok(_) => {
                    notifications.succes(if statut == "planifiee" {
                        "Ouverture programmée : la campagne s'ouvrira et se fermera à ses dates."
                    } else {
                        "Programmation annulée."
                    });
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    };
    if campagnes.is_empty() {
        return view! { <EtatVide titre="Aucune campagne" message="Créez une campagne d'admission ou de réinscription ci-dessous."/> }.into_any();
    }
    view! {
        <section aria-labelledby="ins-campagnes" class="pile">
            <h2 id="ins-campagnes">"Campagnes"</h2>
            <table class="tableau"><caption class="ui-sr">"Campagnes d'inscription"</caption>
                <thead><tr>
                    <th scope="col">"Campagne"</th><th scope="col">"Nature"</th><th scope="col">"Année"</th>
                    <th scope="col">"État"</th><th scope="col">"Dossiers"</th><th scope="col">"Actions"</th>
                </tr></thead>
                <tbody>
                    {campagnes.into_iter().map(|c| {
                        let id = c.id;
                        let total: i64 = c.compteurs.iter().map(|x| x.nombre).sum();
                        let ouverte = c.statut == "ouverte";
                        let libelle_campagne = c.libelle.clone();
                        let champs = c.formulaire.clone();
                        let publiee = c.regles.page_publique;
                        let publiable = c.nature == "admission" || c.nature == "en_cours_annee";
                        let regler = Callback::new(move |_| {
                            regle.set(Some(id));
                            lieu.set(champs.lieu_naissance);
                            filiere.set(champs.filiere);
                            formulaire.set(true);
                        });
                        let basculer = Callback::new(move |_| {
                            cible.set(Some((id, ouverte, libelle_campagne.clone())));
                            confirmer.set(true);
                        });
                        view! {
                            <tr>
                                <th scope="row">{c.libelle.clone()}</th>
                                <td>{libelle_nature(&c.nature)}</td>
                                <td>{c.annee_cible.clone()}</td>
                                <td><Badge libelle=libelle_statut_campagne(&c.statut) ton=ton_statut(&c.statut)/></td>
                                <td>{total}</td>
                                <td>
                                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Dossiers"</Bouton>
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=basculer>{if ouverte { "Fermer" } else { "Ouvrir" }}</Bouton>
                                    {(c.statut == "brouillon" && c.date_ouverture.is_some()).then(|| view! {
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| programmer(id, "planifiee"))>"Programmer l'ouverture"</Bouton>
                                    })}
                                    {(c.statut == "planifiee").then(|| view! {
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| programmer(id, "brouillon"))>"Annuler la programmation"</Bouton>
                                    })}
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| reprendre(id))>"Reprendre pour l'année suivante"</Bouton>
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=regler>"Formulaire"</Bouton>
                                    {publiable.then(|| view! {
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| publier(id, !publiee))>{if publiee { "Retirer de la page publique" } else { "Montrer sur la page publique" }}</Bouton>
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
            <Dialogue ouvert=formulaire titre="Formulaire des familles" id="ins-formulaire-campagne">
                <p>"Champs demandés aux familles, en plus de l'identité, du niveau et du responsable."</p>
                <Case id="ins-form-lieu" libelle="Lieu de naissance de l'élève" coche=lieu/>
                <Case id="ins-form-filiere" libelle="Filière (si l'offre du niveau en propose)" coche=filiere/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| formulaire.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=enregistrer_formulaire>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=confirmer titre="Confirmer l'action" id="ins-confirmer-campagne">
                <p>{move || match cible.get() {
                    Some((_, true, l)) => format!("Fermer la campagne « {l} » ? Les familles ne pourront plus déposer de nouveau dossier ; les dossiers déjà déposés restent instruits."),
                    Some((_, false, l)) => format!("Ouvrir la campagne « {l} » ? Les dossiers sont préparés et les familles peuvent déposer leur demande."),
                    None => String::new(),
                }}</p>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=appliquer>{move || if matches!(cible.get(), Some((_, true, _))) { "Fermer la campagne" } else { "Ouvrir la campagne" }}</Bouton>
                </div>
            </Dialogue>
        </section>
    }.into_any()
}

#[component]
fn NouvelleCampagne(recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let nature = RwSignal::new("admission".to_string());
    let libelle = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let niveaux = RwSignal::new(String::new());
    let pieces = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let delai = RwSignal::new(String::new());
    let date_limite = RwSignal::new(String::new());
    let deux_responsables = RwSignal::new(false);
    let motif = RwSignal::new("facultatif".to_string());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let profil = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some((n, accord)) = preregle_campagne(&profil.get()) {
            nature.set(n.to_string());
            deux_responsables.set(accord);
        }
    });
    let creer = Callback::new(move |_| {
        let n = match niveaux_depuis_texte(&niveaux.get_untracked()) {
            Ok(n) => n,
            Err(m) => return erreur.set(Some(m)),
        };
        let p = match pieces_depuis_texte(&pieces.get_untracked()) {
            Ok(p) => p,
            Err(m) => return erreur.set(Some(m)),
        };
        let regles = match regles_saisies(
            &nature.get_untracked(),
            &delai.get_untracked(),
            &date_limite.get_untracked(),
            deux_responsables.get_untracked(),
            &motif.get_untracked(),
        ) {
            Ok(r) => r,
            Err(m) => return erreur.set(Some(m)),
        };
        let m = message.get_untracked();
        let b = CampagneBody {
            regles,
            nature: nature.get_untracked(),
            libelle: libelle.get_untracked(),
            annee_cible: annee.get_untracked().trim().to_string(),
            message_famille: (!m.trim().is_empty()).then_some(m),
            niveaux: n,
            pieces: p,
            ..Default::default()
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().creer_campagne(&b).await;
            en_cours.set(false);
            match r {
                Ok(c) => {
                    notifications.succes(format!("Campagne « {} » créée (brouillon).", c.libelle));
                    libelle.set(String::new());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <details class="pile">
            <summary>"Nouvelle campagne"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer.run(()); }>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Selection id="ins-profil" libelle="Préremplir selon le type d'établissement" valeur=profil options={
                    std::iter::once((String::new(), "Ne rien préremplir".to_string()))
                        .chain(PROFILS_CAMPAGNE.iter().map(|(c, l)| (c.to_string(), l.to_string())))
                        .collect::<Vec<_>>()
                }/>
                <Selection id="ins-nature" libelle="Nature" valeur=nature options=vec![
                    ("admission".to_string(), "Admission (nouveaux élèves)".to_string()),
                    ("reinscription".to_string(), "Réinscription (élèves actuels)".to_string()),
                    ("affectes".to_string(), "Élèves affectés par l'administration".to_string()),
                ]/>
                <ChampTexte id="ins-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="ins-annee" libelle="Année cible" valeur=annee requis=true placeholder="2027-2028"/>
                <ChampTexte id="ins-niveaux" libelle="Niveaux ouverts" valeur=niveaux aide="Codes séparés par des virgules, capacité facultative : 6EME:120, 5EME"/>
                <ZoneTexte id="ins-pieces" libelle="Pièces demandées" valeur=pieces aide="Une par ligne : code ; libellé ; facultative (obligatoire si rien n'est précisé)"/>
                <ZoneTexte id="ins-message" libelle="Message aux familles" valeur=message/>
                <ChampTexte id="ins-delai" libelle="Jours laissés à la famille pour répondre" valeur=delai genre="number" aide="De 2 à 30. Vide : valeur habituelle."/>
                <ChampTexte id="ins-limite" libelle="Date limite pour les familles" valeur=date_limite genre="date" aide="Facultative."/>
                <Case id="ins-accord" libelle="L'accord de tous les titulaires de l'autorité parentale est demandé" coche=deux_responsables/>
                <Selection id="ins-motif" libelle="Motif d'un refus communiqué à la famille" valeur=motif options=vec![
                    ("facultatif".to_string(), "Au choix, à chaque décision".to_string()),
                    ("toujours".to_string(), "Toujours".to_string()),
                    ("jamais".to_string(), "Jamais".to_string()),
                ]/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Créer la campagne"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn DossiersCampagne(campagne_id: Uuid) -> impl IntoView {
    let dossiers = LocalResource::new(move || async move {
        session::client()
            .dossiers_inscription(Some(campagne_id))
            .await
    });
    let recharger = Callback::new(move |_| dossiers.refetch());
    let ouvert = RwSignal::new(None::<Uuid>);
    let recherche = RwSignal::new(String::new());
    let etat = RwSignal::new(String::new());
    let site = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="ins-dossiers" class="pile">
            <h2 id="ins-dossiers">"Dossiers"</h2>
            {move || match dossiers.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des dossiers…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun dossier pour cette campagne"/> }.into_any(),
                Some(Ok(l)) => {
                    let mut etats: Vec<String> = l.iter().map(|d| d.statut.clone()).collect();
                    etats.sort();
                    etats.dedup();
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Tous les états".to_string()))
                        .chain(etats.into_iter().map(|e| (e.clone(), libelle_statut(&e).to_string())))
                        .collect();
                    let mut sites: Vec<&'static str> = l.iter().filter_map(|d| d.niveau_demande.as_deref().and_then(site_du_niveau)).collect();
                    sites.sort();
                    sites.dedup();
                    let options_sites: Vec<(String, String)> = std::iter::once((String::new(), "Tous les sites".to_string()))
                        .chain(sites.iter().map(|x| (x.to_string(), x.to_string())))
                        .collect();
                    let tous = StoredValue::new(l);
                    view! {
                    <div class="barre-actions">
                        <ChampTexte id="ins-recherche" libelle="Chercher (nom, prénom, numéro)" valeur=recherche/>
                        <Selection id="ins-etat" libelle="État" valeur=etat options=options/>
                        {(sites.len() > 1).then(|| view! { <Selection id="ins-site" libelle="Site" valeur=site options=options_sites/> })}
                    </div>
                    {move || {
                        let l = filtrer_dossiers(tous.get_value(), &recherche.get(), &etat.get(), &site.get());
                        if l.is_empty() {
                            return view! { <p>"Aucun dossier ne correspond."</p> }.into_any();
                        }
                        view! {
                    <p class="texte-attenue">{format!("{} dossier(s)", l.len())}</p>
                    <table class="tableau"><caption class="ui-sr">"Dossiers de la campagne"</caption>
                        <thead><tr>
                            <th scope="col">"Élève"</th><th scope="col">"Niveau"</th><th scope="col">"État"</th>
                            <th scope="col">"Pièces manquantes"</th><th scope="col"><span class="visuellement-cache">"Ouvrir"</span></th>
                        </tr></thead>
                        <tbody>
                            {l.into_iter().map(|d| {
                                let id = d.id;
                                view! {
                                    <tr>
                                        <th scope="row">{format!("{} {}", d.eleve_nom.to_uppercase(), d.eleve_prenom)}</th>
                                        <td>{d.niveau_demande.clone().unwrap_or_default()}</td>
                                        <td><Badge libelle=libelle_statut(&d.statut) ton=ton_statut(&d.statut)/></td>
                                        <td>{d.pieces_manquantes}</td>
                                        <td><Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Instruire"</Bouton></td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                        }.into_any()
                    }}
                    }.into_any()
                },
            }}
            {move || ouvert.get().map(|id| view! { <Instruction id=id apres=recharger/> })}
        </section>
    }
}

#[component]
fn Instruction(id: Uuid, apres: Callback<()>) -> impl IntoView {
    let dossier =
        LocalResource::new(move || async move { session::client().dossier_inscription(id).await });
    let recharger = Callback::new(move |_| {
        dossier.refetch();
        apres.run(());
    });
    view! {
        <section aria-labelledby="ins-instruction" class="pile carte">
            {move || match dossier.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du dossier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(d)) => view! { <DetailDossier dossier=d recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

/// INS-57 : geste de la direction sur un responsable, avec motif et confirmation.
#[component]
fn NonSollicitation(dossier: Uuid, rang: i16, recharger: Callback<()>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let confirmer = Callback::new(move |_| {
        let b = NePasSolliciterBody {
            rang,
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().ne_pas_solliciter_responsable(dossier, &b).await?;
            Ok(format!(
                "Cette personne ne sera plus contactée ({} message(s) et {} invitation(s) annulés).",
                r.envois_annules, r.invitations_annulees
            ))
        });
    });
    view! {
        " "
        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Ne plus solliciter (danger, décision de justice)"</Bouton>
        {move || ouvert.get().then(|| view! {
            <div class="carte">
                <p>"Plus aucune demande d'accord, invitation ou relance ne partira vers cette personne, et les liens déjà reçus cessent de fonctionner."</p>
                <ZoneTexte id=format!("ins-nps-{rang}") libelle="Motif (conservé chiffré, jamais affiché)" valeur=motif requis=true/>
                <Bouton variante=Variante::Secondaire on_click=confirmer en_cours=ecriture.en_cours>"Confirmer"</Bouton>
            </div>
        })}
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn DetailDossier(dossier: DossierDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = dossier.id;
    let erreur = RwSignal::new(None::<String>);
    let motif = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let visible = RwSignal::new(false);
    let executer = move |futur: std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, ApiError>>>,
    >| {
        spawn_local(async move {
            match futur.await {
                Ok(m) => {
                    erreur.set(None);
                    notifications.succes(m);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    };
    let motif_opt = move || {
        let m = motif.get_untracked();
        (!m.trim().is_empty()).then_some(m)
    };
    let statut = move |vers: &'static str| {
        Callback::new(move |_| {
            let b = StatutBody {
                statut: vers.into(),
                motif: motif_opt(),
            };
            executer(Box::pin(async move {
                session::client()
                    .changer_statut_dossier(id, &b)
                    .await
                    .map(|_| "Étape mise à jour.".to_string())
            }))
        })
    };
    let actions = StoredValue::new(dossier.actions.clone());
    let noms = StoredValue::new(
        dossier
            .responsables
            .iter()
            .map(|r| {
                (
                    r.rang,
                    format!(
                        "{} {}",
                        r.formulaire.prenom.clone().unwrap_or_default(),
                        r.formulaire.nom
                    )
                    .trim()
                    .to_string(),
                )
            })
            .collect::<Vec<_>>(),
    );
    let a = move |code: &str| actions.with_value(|v| v.iter().any(|x| x == code));
    let titre = format!(
        "{} {} — {}",
        dossier.eleve.prenom,
        dossier.eleve.nom.to_uppercase(),
        libelle_nature(&dossier.nature)
    );
    view! {
        <h3 id="ins-instruction">{titre}</h3>
        <p>
            <Badge libelle=libelle_statut(&dossier.statut) ton=ton_statut(&dossier.statut)/>
            {dossier.eleve.niveau_demande.clone().map(|n| format!(" · niveau {n}"))}
            {dossier.eleve.regime_demande.clone().map(|r| format!(" · {}", libelle_regime(&r)))}
        </p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <h4>"Responsables"</h4>
        <ul class="liste">
            {dossier.responsables.iter().map(|r| {
                let reserve = r.formulaire.reserve.clone().unwrap_or_default();
                view! {
                    <li>
                        {format!(
                            "{} {} {}{}{}",
                            r.formulaire.prenom.clone().unwrap_or_default(),
                            r.formulaire.nom,
                            r.formulaire.email.clone().map(|e| format!("· {e}")).unwrap_or_else(|| "· sans e-mail".into()),
                            if r.formulaire.meme_foyer { "" } else { " · foyer distinct" },
                            r.invitation.clone().map(|i| format!(" · invitation {i}")).unwrap_or_default(),
                        )}
                        {reserve.ne_pas_solliciter.then(|| view! { " " <Badge libelle="À ne pas solliciter" ton=TonEtat::Avertissement/> })}
                        {reserve.adresse_a_proteger.then(|| view! { " " <Badge libelle="Adresse protégée" ton=TonEtat::Avertissement/> })}
                        {(a("non_solliciter") && r.rang > 1).then(|| view! { <NonSollicitation dossier=id rang=r.rang recharger=recharger/> })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {a("non_solliciter").then(|| view! { <effacement::Consultations dossier=id/> })}
        <h4>"Pièces"</h4>
        <table class="tableau"><caption class="ui-sr">"Pièces du dossier"</caption>
            <thead><tr><th scope="col">"Pièce"</th><th scope="col">"État"</th><th scope="col">"Fichier"</th><th scope="col">"Décision"</th></tr></thead>
            <tbody>
                {dossier.pieces.iter().map(|p| {
                    let code = StoredValue::new(p.code.clone());
                    let decider = move |statut: &'static str| Callback::new(move |_| {
                        let b = PieceDecisionBody { statut: statut.into(), motif: motif_opt() };
                        let c = code.get_value();
                        executer(Box::pin(async move {
                            session::client().decider_piece(id, &c, &b).await.map(|_| "Pièce mise à jour.".to_string())
                        }))
                    });
                    view! {
                        <tr>
                            <th scope="row">{format!("{}{}", p.libelle, if p.obligatoire { " *" } else { "" })}</th>
                            <td><Badge libelle=libelle_statut(&p.statut) ton=ton_statut(&p.statut)/></td>
                            <td>{p.nom_fichier.clone().unwrap_or_default()}</td>
                            <td>{(a("pieces") && piece_a_decider(&p.statut)).then(|| view! {
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=decider("acceptee")>"Accepter"</Bouton>
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=decider("refusee")>"Refuser (motif)"</Bouton>
                            })}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        <ChampTexte id="ins-motif" libelle="Motif (refus de pièce, dossier incomplet, décision)" valeur=motif/>
        <div class="barre-actions">
            {a("statut:en_instruction").then(|| view! { <Bouton variante=Variante::Secondaire on_click=statut("en_instruction")>"Passer en instruction"</Bouton> })}
            {a("statut:incomplet").then(|| view! { <Bouton variante=Variante::Secondaire on_click=statut("incomplet")>"Déclarer incomplet"</Bouton> })}
            {a("relancer").then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| executer(Box::pin(async move {
                    session::client().relancer_dossier(id).await.map(|_| "Relance envoyée.".to_string())
                })))>"Relancer les pièces manquantes"</Bouton>
            })}
        </div>
        {a("pieces").then(|| view! { <pieces::PanneauPieces dossier_id=id recharger=recharger/> <pieces::PanneauAccords dossier_id=id recharger=recharger/> })}
        {(dossier.nature == "admission").then(|| view! {
            <avis::PanneauAvis dossier_id=id/>
            <avis::PanneauConditions dossier_id=id recharger=recharger/>
            <contrat::PanneauContrat dossier_id=id admis={dossier.etat == "admis"}/>
            <frais::PanneauFrais dossier_id=id/>
        })}
        // Lecture : le serveur refuse qui n'a pas le droit ; l'écriture suit le moteur, dans le panneau.
        {(dossier.nature == "admission").then(|| view! {
            <decisions::PanneauDecisions dossier_id=id etat=dossier.etat.clone() recharger=recharger/>
        })}
        {(a("bloquer") || a("debloquer") || a("annuler_validation")).then(|| view! {
            {actions.with_value(|v| {
                let gestes: Vec<String> = v.iter().filter_map(|x| x.strip_prefix("transition:")).map(String::from).collect();
                (!gestes.is_empty()).then(|| view! { <blocage::PanneauTransition dossier_id=id gestes=gestes recharger=recharger/> })
            })}
            <recours::PanneauRecours dossier_id=id/>
            <blocage::PanneauBlocage dossier_id=id bloquer=a("bloquer") debloquer=a("debloquer") annuler=a("annuler_validation") recharger=recharger/>
        })}
        {a("valider").then(|| view! {
            <validation::ValidationDossier id=id noms=noms.get_value() recharger=recharger/>
        })}
        {a("commenter").then(|| view! {
            <form class="pile" on:submit=move |ev| {
                ev.prevent_default();
                let b = CommentaireBody { texte: commentaire.get_untracked(), visible_famille: visible.get_untracked() };
                commentaire.set(String::new());
                executer(Box::pin(async move { session::client().commenter_dossier(id, &b).await.map(|_| "Commentaire ajouté.".to_string()) }));
            }>
                <ZoneTexte id="ins-commentaire" libelle="Commentaire" valeur=commentaire requis=true/>
                <Case id="ins-visible" libelle="Visible de la famille" coche=visible/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Ajouter"</Bouton>
            </form>
        })}
        <h4>"Suivi"</h4>
        <ol class="liste">
            {dossier.suivi.iter().map(|s| view! {
                <li>{format!(
                    "{} — {}{}",
                    s.quand.format("%d/%m/%Y %H:%M"),
                    s.texte.clone().unwrap_or_else(|| libelle_statut(s.statut_apres.as_deref().unwrap_or_default()).to_string()),
                    if s.visible_famille { "" } else { " (interne)" },
                )}</li>
            }).collect_view()}
        </ol>
    }
}

// ---------------------------------------------------------------------------
// Responsables connectés : réinscription
// ---------------------------------------------------------------------------

#[component]
pub fn PageReinscription() -> impl IntoView {
    let dossiers = LocalResource::new(|| async { session::client().mes_reinscriptions().await });
    let recharger = Callback::new(move |_| dossiers.refetch());
    view! {
        <Title text="Réinscription"/>
        <EnTetePage titre="Réinscription" sous_titre="Confirmer la scolarité de l'année prochaine".to_string()/>
        <p>
            "Un autre enfant à inscrire ? "
            <a href=crate::noyau::navigation::PREINSCRIPTION>"Faire une préinscription"</a>
        </p>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé aux responsables légaux."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune réinscription en cours" message="L'établissement ouvrira la campagne de réinscription en temps voulu."/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|d| view! { <CarteReinscription dossier=d recharger=recharger/> }).collect_view().into_any(),
        }}
    }
}

/// Pièces demandées pour la réinscription : leur état, et un dépôt pour chacune de celles qui l'attendent.
#[component]
fn PiecesReinscription(dossier: Uuid, recharger: Callback<()>) -> impl IntoView {
    let pieces =
        LocalResource::new(
            move || async move { session::client().pieces_reinscription(dossier).await },
        );
    // Le succès passe par les notifications : la carte est redessinée juste après le dépôt.
    let notifications = use_notifications();
    let retour = RwSignal::new(None::<String>);
    let envoi = RwSignal::new(false);
    view! {
        {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match pieces.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des pièces demandées…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <h3 class="vs-section-titre">"Pièces demandées"</h3>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|p| {
                        let code = StoredValue::new(p.code.clone());
                        let attendue = deposable(&p);
                        view! {
                            <li>
                                <p><strong>{p.libelle.clone()}</strong>" : "{etat_fichier(&p)}</p>
                                {attendue.then(|| view! {
                                    <DepotPiece champ=format!("rei-depot-{dossier}-{}", p.code) libelle=p.libelle.clone()
                                        en_cours=envoi
                                        envoyer=Callback::new(move |corps: DepotFichiersBody| spawn_local(async move {
                                            if envoi.get_untracked() {
                                                return;
                                            }
                                            envoi.set(true);
                                            let c = code.get_value();
                                            let r = session::client().deposer_reinscription(dossier, &c, &corps).await;
                                            envoi.set(false);
                                            match r {
                                                Ok(_) => {
                                                    retour.set(None);
                                                    notifications.succes("Fichier reçu : il sera vérifié par l'établissement.".to_string());
                                                    pieces.refetch();
                                                    recharger.run(());
                                                }
                                                Err(e) => retour.set(Some(message_echec(e))),
                                            }
                                        }))/>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CarteReinscription(dossier: DossierDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = dossier.id;
    let regime = RwSignal::new(dossier.eleve.regime_demande.clone().unwrap_or_default());
    let motif = RwSignal::new(String::new());
    let date_depart = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Inchangé".to_string()))
        .chain(
            REGIMES
                .iter()
                .map(|r| (r.to_string(), libelle_regime(r).to_string())),
        )
        .collect();
    let deja = deja_confirmee(&dossier.statut);
    let confirmer = Callback::new(move |_| {
        let r = regime.get_untracked();
        let b = ConfirmationReinscriptionBody {
            regime: (!r.is_empty()).then_some(r),
        };
        spawn_local(async move {
            match session::client().confirmer_reinscription(id, &b).await {
                Ok(_) => {
                    let message = if deja {
                        "Régime enregistré."
                    } else {
                        "Réinscription confirmée."
                    };
                    notifications.succes(message.to_string());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let depart = Callback::new(move |_| {
        let b = DepartBody {
            motif: motif.get_untracked(),
            date_depart: date_depart.get_untracked().parse().ok(),
        };
        spawn_local(async move {
            match session::client().annoncer_depart(id, &b).await {
                Ok(_) => {
                    notifications.succes("Départ annoncé à l'établissement.".to_string());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let annuler = Callback::new(move |_| {
        spawn_local(async move {
            match session::client().annuler_depart_eleve(id).await {
                Ok(()) => {
                    notifications.succes("Annonce de départ annulée.".to_string());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let annulable = peut(&dossier, "annuler_depart");
    let modifiable = peut(&dossier, "annoncer_depart");
    let confirmable = peut(&dossier, "confirmer");
    let pid = format!("rei-regime-{id}");
    let mid = format!("rei-motif-{id}");
    let did = format!("rei-date-{id}");
    view! {
        <article class="carte pile" aria-label=format!("Réinscription de {}", dossier.eleve.prenom)>
            <h2>{format!("{} {}", dossier.eleve.prenom, dossier.eleve.nom.to_uppercase())}</h2>
            <p>
                {format!("{} · ", dossier.campagne_libelle)}
                <Badge libelle=libelle_statut(&dossier.statut) ton=ton_statut(&dossier.statut)/>
            </p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {(confirmable && !deja).then(|| view! {
                <Selection id=pid.clone() libelle="Régime l'an prochain" valeur=regime options=options.clone()/>
                <Bouton variante=Variante::Primaire on_click=confirmer>"Confirmer la réinscription"</Bouton>
            })}
            {(confirmable && deja).then(|| view! {
                <p>"Votre réinscription est confirmée."</p>
                <details>
                    <summary>"Changer le régime"</summary>
                    <Selection id=pid.clone() libelle="Régime l'an prochain" valeur=regime options=options.clone()/>
                    <Bouton variante=Variante::Secondaire on_click=confirmer>"Enregistrer le régime"</Bouton>
                </details>
            })}
            <PiecesReinscription dossier=id recharger=recharger/>
            {(modifiable && !confirmable).then(|| view! {
                <p>"La date limite de réinscription est passée. Contactez le secrétariat, qui peut la prolonger."</p>
            })}
            {modifiable.then(|| view! {
                <details>
                    <summary>"Mon enfant quitte l'établissement"</summary>
                    <ChampTexte id=mid.clone() libelle="Motif du départ" valeur=motif requis=true/>
                    <ChampTexte id=did.clone() libelle="Date du départ (sinon : fin de l'année)" valeur=date_depart genre="date"/>
                    <Bouton variante=Variante::Danger on_click=depart>"Annoncer le départ"</Bouton>
                </details>
            })}
            {annulable.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=annuler>"Finalement, mon enfant reste"</Bouton>
            })}
        </article>
    }
}
