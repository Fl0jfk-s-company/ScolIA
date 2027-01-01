//! Fiche élève 360° (socle 2, lot S2-1) : identité, scolarité, responsables et contacts,
//! accès aux sections existantes du dossier, chronologie, actions métier.
//!
//! Routes d'`ent-api` : `GET /dossier/eleves/{id}/fiche|chronologie`, `POST /dossier/personnes`,
//! `POST /dossier/eleves/{id}/responsables|contacts`, `POST /dossier/liens/{id}/suspendre|
//! retablir`, `PUT /dossier/eleves/{id}/payeurs`, `POST|DELETE /dossier/contacts/{id}…`.
//! Le serveur décide de tout (droits, sections, minimisation, actions proposées) : l'écran
//! n'affiche que ce que la fiche contient et que les actions qu'elle annonce.

mod actions;
pub mod appel_famille;
mod appel_famille;
mod conflit;
mod deces;
mod interdictions;
pub mod modele;
mod modification_lien;
mod relais;
mod responsables_interdits;

pub use responsables_interdits::PageResponsablesInterdits;

use ent_web_api::{ApiError, EntreeChronologieDto, FicheEleveDto, ResponsableDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, FiltrePastille, LienBouton, Niveau, Squelette,
    Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use actions::{
    DialogueContact, DialoguePayeurs, DialogueResponsable, DialogueRetablir, DialogueRubriques,
    DialogueSuspension,
};
use modele::{
    coordonnees, droits_du_lien, etat_lien, filtrer_chronologie, libelle_annee, libelle_domaine,
    libelle_etat_inscription, libelle_garde, libelle_motif_entree, lien_action, message_masque,
    nom_personne, peut, resume_scolarite, sections_accessibles, EtatLien, ACTION_PAYEURS,
    ACTION_PERSONNES, ACTION_SUSPENDRE,
};

/// Nombre d'entrées de chronologie demandées au serveur.
const CHRONOLOGIE_MAX: usize = 200;

/// Adresse de la fiche d'un élève.
pub fn adresse_fiche(eleve_id: Uuid) -> String {
    format!("{}/{eleve_id}", navigation::ELEVES)
}

#[component]
pub fn PageFicheEleve() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let fiche = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().fiche_dossier(id).await,
                None => Err(ApiError::Introuvable("identifiant d'élève invalide".into())),
            }
        }
    });
    let recharger = Callback::new(move |_| fiche.refetch());
    view! {
        <Title text="Dossier de l'élève"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">
                {move || match fiche.get() {
                    Some(Ok(f)) => format!("{} {}", f.prenom, f.nom.to_uppercase()),
                    _ => "Dossier de l'élève".to_string(),
                }}
            </span>
        </nav>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Dossier inaccessible" message="Cet élève n'existe pas, n'appartient pas à votre établissement, ou son dossier ne vous est pas ouvert.">
                    <LienBouton href=navigation::ACCUEIL variante=Variante::Secondaire>"Revenir à l'accueil"</LienBouton>
                </EtatVide>
            }
                .into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(f)) => view! { <ContenuFiche fiche=f recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuFiche(fiche: FicheEleveDto, recharger: Callback<()>) -> impl IntoView {
    let famille = use_droits().get_untracked().portail_famille;
    let eleve_id = fiche.eleve_id;
    let titre = format!("{} {}", fiche.prenom, fiche.nom.to_uppercase());
    let surtitre = fiche
        .classe
        .clone()
        .map(|c| format!("Classe {c}"))
        .unwrap_or_else(|| "Sans classe".into());
    let mut details = vec![match fiche.statut.as_str() {
        "actif" => "Scolarisé".to_string(),
        "sorti" => "Sorti de l'établissement".to_string(),
        "preinscrit" => "Préinscrit".to_string(),
        autre => autre.to_string(),
    }];
    if let Some(a) = fiche.age_ans {
        details.push(format!("{a} ans"));
    }
    if fiche.majeur {
        details.push("majeur".into());
    }
    if let Some(r) = fiche.regime.clone().filter(|r| !r.trim().is_empty()) {
        details.push(format!(
            "régime {}",
            crate::composants_metier::regime_lisible(&r)
        ));
    }
    let sous_titre = details.join(" · ");

    let actions = StoredValue::new(fiche.actions.clone());
    let gerer = peut(&fiche.actions, ACTION_PERSONNES);
    let payeurs = peut(&fiche.actions, ACTION_PAYEURS);
    let suspendre = peut(&fiche.actions, ACTION_SUSPENDRE);
    let peut_ajouter_contact = gerer || famille;

    // Dialogues d'action.
    let ouvrir_responsable = RwSignal::new(false);
    let ouvrir_payeurs = RwSignal::new(false);
    let ouvrir_contact = RwSignal::new(false);
    let a_suspendre = RwSignal::new(None::<(Uuid, String)>);
    let a_retablir = RwSignal::new(None::<(Uuid, String)>);
    let a_regler = RwSignal::new(None::<(Uuid, String)>);
    let a_modifier = RwSignal::new(None::<ResponsableDto>);
    let a_declarer_decede = RwSignal::new(None::<(Uuid, String)>);
    let responsables = StoredValue::new(fiche.responsables.clone());
    let sections = sections_accessibles(&fiche, famille);
    let alertes = fiche.alertes.clone();
    let interdictions = fiche.interdictions.clone();
    let liste_interdictions = fiche.responsables.clone();
    let moteur = use_droits_moteur();
    let protections = fiche.protections.clone();
    let contacts = fiche.contacts.clone();
    let liste_responsables = fiche.responsables.clone();
    let date_entree = fiche.date_entree;
    let mut identite = vec![
        ("Nom", fiche.nom.to_uppercase()),
        ("Prénom", fiche.prenom.clone()),
    ];
    if let Some(d) = fiche.date_naissance {
        identite.push(("Né(e) le", d.format("%d/%m/%Y").to_string()));
    }
    if let Some(ine) = fiche.ine.clone().filter(|i| !i.trim().is_empty()) {
        identite.push(("INE", ine));
    }
    if let Some(c) = fiche.classe.clone() {
        identite.push(("Classe", c));
    }
    // Groupes de champs fermés pour ce lecteur : l'écran dit toujours pourquoi.
    let masques_identite: Vec<String> = fiche
        .masques
        .iter()
        .map(|m| m.message.clone())
        .chain(fiche.masquages.iter().map(|m| m.message.clone()))
        .collect();

    let nouveau = use_query_map().with_untracked(|q| q.get("nouveau").is_some());

    view! {
        <EnTetePage titre=titre surtitre=surtitre sous_titre=sous_titre>
            {gerer.then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvrir_responsable.set(true))>
                    "Ajouter un responsable"
                </Bouton>
            })}
            <Show when=move || moteur.with(|d| d.a("personnes.gerer") || d.a("liens.juridique.gerer") || d.a("remise.interdire"))>
                <LienBouton href=format!("/web/eleves/{eleve_id}/famille") variante=Variante::Secondaire>
                    "Situation familiale"
                </LienBouton>
            </Show>
        </EnTetePage>
        {nouveau.then(|| view! { <SuiteCreation eleve_id=eleve_id/> })}
        <crate::modules::notifications::vie_scolaire::PastilleAPrevenir
            eleves=crate::modules::notifications::vie_scolaire::eleves_a_prevenir()
            eleve_id=eleve_id
        />
        {(!alertes.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Points à vérifier">
                <ul>{alertes.into_iter().map(|a| view! { <li>{a}</li> }).collect_view()}</ul>
            </Alerte>
        })}

        {(!protections.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="À ne pas solliciter">
                <ul>{protections.into_iter().map(|p| view! { <li>{modele::libelle_protection(&p)}</li> }).collect_view()}</ul>
                <p>"Aucun envoi automatique (invitation, relance, message) n'est adressé à cette personne. Cette mention n'est jamais visible des familles."</p>
            </Alerte>
        })}

        <interdictions::Interdictions eleve_id=eleve_id liste=interdictions responsables=liste_interdictions recharger=recharger/>

        <section class="classe-section" aria-labelledby="fiche-identite">
            <h2 id="fiche-identite">"Identité"</h2>
            <dl class="fiche-identite">
                {identite.into_iter().map(|(t, v)| view! { <div class="fiche-identite__ligne"><dt>{t}</dt><dd>{v}</dd></div> }).collect_view()}
            </dl>
            {masques_identite.into_iter().map(|m| view! { <p class="texte-attenue">{m}</p> }).collect_view()}
        </section>

        <ScolariteEleve eleve_id=eleve_id date_entree=date_entree/>

        {(!famille).then(|| view! { <appel_famille::JoindreFamille eleve_id=eleve_id/> })}
        {(!famille).then(|| view! { <crate::modules::suivi_protection::SuiviSurFiche eleve_id=eleve_id/> })}
        <Show when=move || moteur.with(|d| d.a("eleves.scolarite.gerer"))>
            <crate::composants_metier::retrait_anniversaire::RetraitAnniversaire eleve_id=eleve_id/>
        </Show>

        <section class="classe-section" aria-labelledby="fiche-responsables">
            <div class="fiche-section__tete">
                <h2 id="fiche-responsables">"Responsables"</h2>
                {payeurs.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| ouvrir_payeurs.set(true))>
                        "Définir les payeurs"
                    </Bouton>
                })}
            </div>
            <TableResponsables
                responsables=liste_responsables
                suspendre=suspendre
                a_suspendre=a_suspendre
                a_retablir=a_retablir
                a_regler=a_regler
                a_modifier=a_modifier
                a_declarer_decede=a_declarer_decede
                modifier=gerer
                regler=Signal::derive(move || moteur.with(|d| d.a("liens.juridique.gerer")))
            />
            {gerer.then(|| view! { <actions::LiensEnAttente eleve_id=eleve_id recharger=recharger/> })}
        </section>

        {(!famille).then(|| view! { <conflit::ConflitInteret eleve_id=eleve_id/> })}

        <section class="classe-section" aria-labelledby="fiche-contacts">
            <div class="fiche-section__tete">
                <h2 id="fiche-contacts">"Contacts d'urgence"</h2>
                {peut_ajouter_contact.then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| ouvrir_contact.set(true))>
                        {if gerer { "Ajouter un contact" } else { "Proposer un contact" }}
                    </Bouton>
                })}
            </div>
            <actions::ListeContacts contacts=contacts gerer=gerer recharger=recharger/>
            {gerer.then(|| view! { <relais::Relais eleve_id=eleve_id/> })}
        </section>

        <section class="classe-section" aria-labelledby="fiche-sections">
            <h2 id="fiche-sections">"Dossier"</h2>
            {if sections.is_empty() {
                view! { <p class="texte-attenue">"Aucune autre section du dossier ne vous est ouverte."</p> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {sections.into_iter().map(|s| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{s.titre}</span>
                                    <span class="ui-liste__detail">{s.detail}</span>
                                </div>
                                {s.lien.map(|l| view! { <a href=l>"Ouvrir"<span class="ui-sr">{format!(" : {}", s.titre)}</span></a> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>

        {move || {
            let liste = actions.get_value();
            (!liste.is_empty()).then(|| view! {
                <section class="classe-section" aria-labelledby="fiche-actions">
                    <h2 id="fiche-actions">"Actions possibles"</h2>
                    <ul class="ui-liste">
                        {liste.into_iter().map(|a| {
                            let lien = lien_action(&a.code);
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__principal">{a.libelle.clone()}</span>
                                    {lien.map(|l| view! { <a href=l>"Ouvrir"<span class="ui-sr">{format!(" : {}", a.libelle)}</span></a> })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            })
        }}

        <Chronologie eleve_id=eleve_id/>

        <DialogueResponsable ouvert=ouvrir_responsable eleve_id=eleve_id recharger=recharger/>
        <DialoguePayeurs ouvert=ouvrir_payeurs eleve_id=eleve_id responsables=responsables recharger=recharger/>
        <DialogueContact ouvert=ouvrir_contact eleve_id=eleve_id proposition=!gerer recharger=recharger/>
        <DialogueSuspension lien=a_suspendre recharger=recharger/>
        <DialogueRetablir lien=a_retablir recharger=recharger/>
        <DialogueRubriques lien=a_regler recharger=recharger/>
        <modification_lien::DialogueModifierLien lien=a_modifier recharger=recharger/>
        <deces::DialogueDeces personne=a_declarer_decede recharger=recharger/>
    }
}

#[component]
fn ScolariteEleve(eleve_id: Uuid, date_entree: Option<chrono::NaiveDate>) -> impl IntoView {
    let scolarite = LocalResource::new(move || async move {
        let client = session::client();
        let s = client.scolarite_eleve(eleve_id).await;
        // Libellés d'années : facultatif (le référentiel peut ne pas être ouvert à ce lecteur).
        let annees = match &s {
            Ok(v) if v.inscriptions.iter().all(|i| i.annee_libelle.is_some()) => Vec::new(),
            Ok(_) => client
                .annees_statut()
                .await
                .map(|v| v.into_iter().map(|a| (a.id, a.libelle)).collect::<Vec<_>>())
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        (s, annees)
    });
    view! {
        <section class="classe-section" aria-labelledby="fiche-scolarite">
            <h2 id="fiche-scolarite">"Scolarité"</h2>
            {move || match scolarite.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la scolarité…"/> }.into_any(),
                Some((Err(ApiError::Interdit(_)), _)) => view! {
                    <p class="texte-attenue">"La scolarité de cet élève ne vous est pas ouverte."</p>
                }.into_any(),
                Some((Err(e), _)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| scolarite.refetch())/> }.into_any(),
                Some((Ok(s), annees)) => {
                    let entree = s.scolarisations.iter().map(|x| x.date_entree).max().or(date_entree);
                    let resume = resume_scolarite(&s.statut, entree);
                    view! {
                        <p class="fiche-scolarite__resume">{resume}</p>
                        {(!s.scolarisations.is_empty()).then(|| view! {
                            <h3>"Scolarisations"</h3>
                            <ul class="ui-liste">
                                {s.scolarisations.iter().map(|x| {
                                    let periode = match x.date_sortie {
                                        Some(f) => format!("du {} au {}", x.date_entree.format("%d/%m/%Y"), f.format("%d/%m/%Y")),
                                        None => format!("depuis le {}", x.date_entree.format("%d/%m/%Y")),
                                    };
                                    view! { <li class="ui-liste__element"><span class="ui-liste__principal">{format!("{periode} · {}", libelle_motif_entree(&x.motif_entree))}</span></li> }
                                }).collect_view()}
                            </ul>
                        })}
                        {(!s.inscriptions.is_empty()).then(|| view! {
                            <h3>"Inscriptions annuelles"</h3>
                            <ul class="ui-liste">
                                {s.inscriptions.iter().map(|i| view! {
                                    <li class="ui-liste__element"><span class="ui-liste__principal">
                                        {format!("{} · {}", i.annee_libelle.as_ref().map(|l| format!("Année {l}")).unwrap_or_else(|| libelle_annee(i.annee_id, &annees)), libelle_etat_inscription(&i.etat))}
                                    </span></li>
                                }).collect_view()}
                            </ul>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn TableResponsables(
    responsables: Vec<ResponsableDto>,
    suspendre: bool,
    a_suspendre: RwSignal<Option<(Uuid, String)>>,
    a_retablir: RwSignal<Option<(Uuid, String)>>,
    a_regler: RwSignal<Option<(Uuid, String)>>,
    regler: Signal<bool>,
    a_modifier: RwSignal<Option<ResponsableDto>>,
    a_declarer_decede: RwSignal<Option<(Uuid, String)>>,
    modifier: bool,
) -> impl IntoView {
    if responsables.is_empty() {
        return view! { <p class="texte-attenue">"Aucun responsable enregistré."</p> }.into_any();
    }
    let jour = aujourdhui();
    let foyers = modele::libelles_foyers(&responsables);
    view! {
        <div class="ui-tableau-cadre">
            <div class="ui-tableau-defile">
                <table class="ui-tableau ui-tableau--cartes">
                    <caption class="ui-sr">"Responsables de l'élève"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Personne"</th>
                            <th scope="col">"Lien"</th>
                            <th scope="col">"État"</th>
                            <th scope="col">"Droits"</th>
                            <th scope="col">"Coordonnées"</th>
                            {suspendre.then(|| view! { <th scope="col"><span class="ui-sr">"Actions"</span></th> })}
                        </tr>
                    </thead>
                    <tbody>
                        {responsables.into_iter().map(|r| {
                            let nom = nom_personne(&r.personne);
                            let etat = etat_lien(&r, jour);
                            let ton = match etat {
                                EtatLien::Actif => TonEtat::Ok,
                                EtatLien::Suspendu => TonEtat::Mal,
                                EtatLien::Termine | EtatLien::AVenir => TonEtat::Neutre,
                            };
                            let mut lien = modele::libelle_lien(&r.lien);
                            if r.autorite_parentale {
                                lien.push_str(" · autorité parentale");
                            }
                            let garde = libelle_garde(r.garde.as_deref());
                            let droits = droits_du_lien(&r);
                            let droits = if let Some(m) = message_masque(&r.masque, "F3") {
                                m
                            } else if droits.is_empty() {
                                "aucun".to_string()
                            } else {
                                droits.join(", ")
                            };
                            let foyer = r.foyer_id.and_then(|id| foyers.get(&id).cloned()).or_else(|| r.foyer_libelle.clone()).map(|f| format!("Foyer : {f}"));
                            let payeur = modele::mention_payeur(&r);
                            let coords = coordonnees(&r.personne);
                            let mut coords = if let Some(m) = message_masque(&r.masque, "F1") {
                                m
                            } else if coords.is_empty() {
                                "—".to_string()
                            } else {
                                coords.join(" · ")
                            };
                            if let Some(m) = message_masque(&r.masque, "F2") {
                                coords.push_str(&format!(" · adresse : {m}"));
                            }
                            let compte = if r.personne.a_compte { "avec compte" } else { "sans compte" };
                            let (lien_id, pour) = (r.lien_id, nom.clone());
                            let suspendu = r.suspendu_le.is_some();
                            let reglable = nom.clone();
                            // Des droits masqués sont neutres : les réécrire les effacerait.
                            let a_editer = (modifier && r.lien != "eleve_majeur" && message_masque(&r.masque, "F3").is_none())
                                .then(|| (r.clone(), nom.clone()));
                            let deces = (modifier && r.lien != "eleve_majeur").then(|| (r.personne.id, nom.clone()));
                            view! {
                                <tr>
                                    <th scope="row">
                                        {nom}
                                        <span class="ui-liste__detail">{format!(" ({compte})")}</span>
                                    </th>
                                    <td data-label="Lien">{lien}<br/><span class="texte-attenue">{garde}</span>{foyer.map(|f| view! { <br/><span class="texte-attenue">{f}</span> })}</td>
                                    <td data-label="État"><Badge libelle=etat.libelle() ton=ton/></td>
                                    <td data-label="Droits">{droits}{payeur.map(|p| view! { <br/><span class="texte-attenue">{p}</span> })}
                                        <Show when=move || regler.get()>
                                            <br/>
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                                libelle_accessible=format!("Choisir ce que {reglable} voit")
                                                on_click={
                                                    let qui = reglable.clone();
                                                    Callback::new(move |_| a_regler.set(Some((lien_id, qui.clone()))))
                                                }>
                                                "Choisir ses accès"
                                            </Bouton>
                                        </Show>
                                        {a_editer.map(|(r, qui)| view! {
                                            <br/>
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte
                                                libelle_accessible=format!("Modifier le lien de {qui}")
                                                on_click=Callback::new(move |_| a_modifier.set(Some(r.clone())))>
                                                "Modifier le lien"
                                            </Bouton>
                                        })}
                                        {deces.map(|(id, qui)| view! {
                                            <br/>
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte
                                                libelle_accessible=format!("Signaler le décès de {qui}")
                                                on_click=Callback::new(move |_| a_declarer_decede.set(Some((id, qui.clone()))))>
                                                "Signaler un décès"
                                            </Bouton>
                                        })}
                                    </td>
                                    <td data-label="Coordonnées">{coords}</td>
                                    {suspendre.then(|| view! {
                                        <td>
                                            {if suspendu {
                                                view! {
                                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                                        libelle_accessible=format!("Rétablir le lien de {pour}")
                                                        on_click=Callback::new(move |_| a_retablir.set(Some((lien_id, pour.clone()))))>
                                                        "Rétablir"
                                                    </Bouton>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <Bouton variante=Variante::Danger taille=Taille::Compacte
                                                        libelle_accessible=format!("Suspendre le lien de {pour}")
                                                        on_click=Callback::new(move |_| a_suspendre.set(Some((lien_id, pour.clone()))))>
                                                        "Suspendre"
                                                    </Bouton>
                                                }.into_any()
                                            }}
                                        </td>
                                    })}
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </div>
    }
    .into_any()
}

#[component]
fn Chronologie(eleve_id: Uuid) -> impl IntoView {
    let chrono = LocalResource::new(move || async move {
        session::client()
            .chronologie_eleve(eleve_id, CHRONOLOGIE_MAX)
            .await
    });
    let domaine = RwSignal::new(None::<String>);
    view! {
        <section class="classe-section" aria-labelledby="fiche-chronologie">
            <h2 id="fiche-chronologie">"Chronologie"</h2>
            {move || match chrono.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la chronologie…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <p class="texte-attenue">"La chronologie de cet élève ne vous est pas ouverte."</p>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| chrono.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun fait enregistré pour le moment."</p> }.into_any(),
                Some(Ok(l)) => view! { <ListeChronologie entrees=l domaine=domaine/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeChronologie(
    entrees: Vec<EntreeChronologieDto>,
    domaine: RwSignal<Option<String>>,
) -> impl IntoView {
    let domaines = modele::domaines_presents(&entrees);
    let total = entrees.len();
    let toutes = StoredValue::new(entrees);
    let visibles = Memo::new(move |_| {
        let d = domaine.get();
        toutes.with_value(|t| filtrer_chronologie(t, d.as_deref()))
    });
    view! {
        <div class="appel-pastilles" role="group" aria-label="Filtrer la chronologie par domaine">
            <FiltrePastille
                libelle="Tout"
                nombre=Signal::derive(move || total)
                actif=Signal::derive(move || domaine.get().is_none())
                teinte="present"
                on_click=Callback::new(move |_| domaine.set(None))
            />
            {domaines.into_iter().map(|(d, n)| {
                let code = d.clone();
                let code_actif = d.clone();
                view! {
                    <FiltrePastille
                        libelle=libelle_domaine(&d)
                        nombre=Signal::derive(move || n)
                        actif=Signal::derive(move || domaine.get().as_deref() == Some(code_actif.as_str()))
                        teinte="en_attente"
                        on_click=Callback::new(move |_| domaine.set(Some(code.clone())))
                    />
                }
            }).collect_view()}
        </div>
        <ol class="ui-liste fiche-chronologie">
            <For
                each=move || visibles.get()
                key=|e| (e.quand, e.titre.clone(), e.source.clone())
                children=move |e| {
                    let date = e.quand.format("%d/%m/%Y").to_string();
                    view! {
                        <li class="ui-liste__element">
                            <span class="fiche-chronologie__date">{date}</span>
                            <div class="ui-liste__principal">
                                <span class="ui-liste__titre">{e.titre.clone()}</span>
                                <span class="ui-liste__detail">{libelle_domaine(&e.domaine)}</span>
                            </div>
                        </li>
                    }
                }
            />
        </ol>
    }
}

/// Après la création d'un dossier : ce qu'il reste à faire, dans l'ordre.
#[component]
fn SuiteCreation(eleve_id: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Alerte niveau=Niveau::Info titre="Dossier créé : la suite">
            <ol>
                <li>"Ajoutez les responsables (bouton « Ajouter un responsable »), avec leur adresse électronique."</li>
                <li>"Puis désignez qui paie (« Définir les payeurs »)."</li>
                <li><a href=format!("/web/eleves/{eleve_id}/gerer")>"Complétez la scolarité : régime, enseignements, identifiants"</a></li>
                {move || moteur.get().a("facturation.gerer").then(|| view! {
                    <li><a href="/web/comptabilite">"Vérifiez la facturation (arrivée en cours d'année)"</a></li>
                })}
            </ol>
        </Alerte>
    }
}
