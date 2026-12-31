//! Matières et offre d'enseignements (socle 5, lot S5) : `/web/referentiel/offre`. Deux sections : le
//! catalogue des matières de l'établissement (créer, modifier, archiver) et l'offre d'enseignements d'une
//! année (consulter, fermer avec aperçu, rouvrir). Routes `/structure/matieres` et `/structure/offres` d'`ent-api` :
//! les droits (`referentiel.lire`, `referentiel.gerer`), l'unicité des codes et l'effet d'une fermeture sont décidés par le
//! serveur ; `modele.rs` guide la saisie. Créer une offre, ses prérequis et les règles de choix : voir `offre_gestion`.

mod fusion;
pub mod modele;
mod nationale;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_offre::{ApercuFermetureDto, MatiereDto, OffreDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    composer_creation, composer_fermeture, composer_modification, est_archivee, etat_offre,
    familles, filtrer_matieres, filtrer_offres, libelle_admission, libelle_modalite,
    libelle_public, offre_fermee, offre_pleine, phrase_apercu, resume_effectifs, resume_matieres,
    trier_offres, ErreurChamp, SaisieFormMatiere, Section,
};

/// Droit d'écriture sur le référentiel (moteur) ; le serveur refuse de toute façon sans `referentiel.gerer`.
fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

/// Fermer une offre exige, en plus de `referentiel.gerer`, le rôle Direction ou Admin (le serveur le vérifie) :
/// le bouton n'est proposé qu'à ces profils (`gerer_roles` = Admin et Direction).
fn peut_fermer() -> Signal<bool> {
    let gerer = peut_gerer();
    let droits = use_droits();
    Signal::derive(move || gerer.get() && droits.get().gerer_roles)
}

pub const ADRESSE: &str = "/web/referentiel/offre";

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageMatieresOffre() -> impl IntoView {
    let section = RwSignal::new(Section::Matieres.code().to_string());
    view! {
        <Title text="Matières et offre d'enseignements"/>
        <EnTeteReferentiel
            titre="Matières et offre d'enseignements"
            sous_titre="Le catalogue des matières de l'établissement et ce qui est proposé aux élèves chaque année."
            courant=ADRESSE
        />
        <Segmente
            nom="mo-section"
            legende="Section"
            options=vec![
                OptionSegment::new(Section::Matieres.code(), "Matières"),
                OptionSegment::new(Section::Offre.code(), "Offre de l'année"),
            ]
            valeur=section
        />
        {move || match Section::depuis_code(&section.get()) {
            Section::Matieres => view! { <SectionMatieres/> }.into_any(),
            Section::Offre => view! { <SectionOffre/> }.into_any(),
        }}
    }
}

// ───────────────────────── Matières ─────────────────────────

#[component]
fn SectionMatieres() -> impl IntoView {
    let gerer = peut_gerer();
    let droits_fusion = use_droits_moteur();
    let archivees = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let famille = RwSignal::new(String::new());
    let ressource = LocalResource::new(move || {
        let a = archivees.get();
        async move { session::client().matieres_structure(a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let creer_ouvert = RwSignal::new(false);
    let modifier_ouvert = RwSignal::new(false);
    let cible = RwSignal::new(None::<MatiereDto>);
    view! {
        <section class="ra-section" aria-labelledby="mo-matieres">
            <h2 id="mo-matieres" class="vs-section-titre">"Matières"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || gerer.get().then(|| view! {
                <div class="ui-barre-action">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| creer_ouvert.set(true))>"Ajouter une matière"</Bouton>
                </div>
            })}
            <div class="ra-formulaire mo-filtres">
                <ChampTexte id="mo-recherche" libelle="Rechercher (code, libellé, code national)" valeur=texte genre="search"/>
                {move || match ressource.get() {
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Toutes les familles".to_string())];
                        options.extend(familles(&l).into_iter().map(|f| (f.clone(), f)));
                        view! { <Selection id="mo-famille" libelle="Famille" valeur=famille options=options/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <Case id="mo-archivees" libelle="Afficher aussi les matières archivées" coche=archivees/>
            </div>
            {move || match ressource.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des matières…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune matière" message="Le catalogue des matières de l'établissement est vide."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let total = l.len();
                    let vues = filtrer_matieres(&l, &texte.get(), &famille.get());
                    let resume = resume_matieres(vues.len(), total);
                    view! {
                        <p class="texte-attenue" role="status">{resume}</p>
                        <TableauMatieres matieres=vues ecriture=ecriture cible=cible ouvert=modifier_ouvert/>
                    }.into_any()
                }
            }}
            {move || gerer.get().then(|| view! { <nationale::Nationale ecriture=ecriture/> })}
            {move || droits_fusion.with(|d| d.a("matieres.fusionner")).then(|| view! { <fusion::Fusion matieres=ressource ecriture=ecriture/> })}
            {move || gerer.get().then(|| view! {
                <DialogueMatiere ouvert=creer_ouvert ecriture=ecriture existante=None/>
            })}
            {move || gerer.get().then(|| view! {
                <DialogueMatiere ouvert=modifier_ouvert ecriture=ecriture existante=Some(cible)/>
            })}
        </section>
    }
}

#[component]
fn TableauMatieres(
    matieres: Vec<MatiereDto>,
    ecriture: Ecriture,
    cible: RwSignal<Option<MatiereDto>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    if matieres.is_empty() {
        return view! { <EtatVide titre="Aucun résultat" message="Aucune matière ne correspond à la recherche."/> }.into_any();
    }
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Matières de l'établissement"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Code"</th>
                        <th scope="col">"Libellé"</th>
                        <th scope="col">"Famille"</th>
                        <th scope="col">"Code national"</th>
                        <th scope="col">"État"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {matieres.into_iter().map(|m| {
                        let archivee = est_archivee(&m);
                        let id = m.id;
                        let nom = m.libelle.clone();
                        let pour_modifier = m.clone();
                        let famille = m.famille.clone().unwrap_or_else(|| "—".to_string());
                        let national = m.code_national.clone().unwrap_or_else(|| "—".to_string());
                        let etiquette_archive = format!("{} la matière {}", if archivee { "Restaurer" } else { "Archiver" }, nom);
                        let etiquette_modifier = format!("Modifier la matière {nom}");
                        view! {
                            <tr>
                                <th scope="row">{m.code.clone()}</th>
                                <td>{m.libelle.clone()}{m.libelle_court.clone().map(|c| view! { <span class="texte-attenue">{format!(" ({c})")}</span> })}</td>
                                <td>{famille}</td>
                                <td>{national}</td>
                                <td>{if archivee { view! { <Badge libelle="Archivée"/> }.into_any() } else { view! { <Badge libelle="Active" ton=TonEtat::Ok/> }.into_any() }}</td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let pm = pour_modifier.clone();
                                        let (e1, e2) = (etiquette_modifier.clone(), etiquette_archive.clone());
                                        view! {
                                            {(!archivee).then(|| view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=e1
                                                    on_click=Callback::new(move |_| { cible.set(Some(pm.clone())); ouvert.set(true); })>"Modifier"</Bouton>
                                            })}
                                            <Bouton variante=Variante::Discret libelle_accessible=e2
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().archiver_matiere_structure(id, !archivee).await?;
                                                        Ok(if archivee { "Matière restaurée." } else { "Matière archivée." }.to_string())
                                                    });
                                                })>{if archivee { "Restaurer" } else { "Archiver" }}</Bouton>
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }.into_any()
}

/// Création (`existante = None`) ou modification (`existante = Some(cible)`) : deux instances, car le titre d'un
/// `Dialogue` est statique. Le code d'une matière ne se modifie pas.
#[component]
fn DialogueMatiere(
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
    existante: Option<RwSignal<Option<MatiereDto>>>,
) -> impl IntoView {
    let creation = existante.is_none();
    let (code, libelle, court, couleur, famille, national) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let rien_a_changer = RwSignal::new(false);
    // Une envoi est en attente de réponse : la boîte reste ouverte tant que l'écriture n'a pas réussi, pour ne
    // pas perdre la saisie (doublon de code, refus du serveur) ; l'erreur s'affiche dans la boîte.
    let envoye = RwSignal::new(false);
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            erreurs.set(Vec::new());
            rien_a_changer.set(false);
            if creation {
                for s in [code, libelle, court, couleur, famille, national] {
                    s.set(String::new());
                }
            }
        }
    });
    if let Some(cible) = existante {
        Effect::new(move |_| {
            if let Some(m) = cible.get() {
                let f = SaisieFormMatiere::depuis(&m);
                code.set(f.code);
                libelle.set(f.libelle);
                court.set(f.libelle_court);
                couleur.set(f.couleur);
                famille.set(f.famille);
                national.set(f.code_national);
                erreurs.set(Vec::new());
                rien_a_changer.set(false);
            }
        });
    }
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieFormMatiere {
            code: code.get_untracked(),
            libelle: libelle.get_untracked(),
            libelle_court: court.get_untracked(),
            couleur: couleur.get_untracked(),
            famille: famille.get_untracked(),
            code_national: national.get_untracked(),
        };
        match existante {
            None => match composer_creation(&saisie) {
                Err(e) => erreurs.set(e),
                Ok(corps) => {
                    erreurs.set(Vec::new());
                    envoye.set(true);
                    ecriture.lancer(async move {
                        let m = session::client().creer_matiere_structure(&corps).await?;
                        Ok(format!("Matière « {} » ajoutée.", m.libelle))
                    });
                }
            },
            Some(cible) => {
                let Some(avant) = cible.get_untracked() else {
                    return;
                };
                match composer_modification(&avant, &saisie) {
                    Err(e) => erreurs.set(e),
                    Ok(None) => rien_a_changer.set(true),
                    Ok(Some(modif)) => {
                        erreurs.set(Vec::new());
                        let id = avant.id;
                        envoye.set(true);
                        ecriture.lancer(async move {
                            let m = session::client()
                                .modifier_matiere_structure(id, &modif)
                                .await?;
                            Ok(format!("Matière « {} » modifiée.", m.libelle))
                        });
                    }
                }
            }
        }
    };
    let (titre, id_dialogue) = if creation {
        ("Ajouter une matière", "dlg-matiere-creer")
    } else {
        ("Modifier la matière", "dlg-matiere-modifier")
    };
    view! {
        <Dialogue ouvert=ouvert titre=titre id=id_dialogue>
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                {creation.then(|| view! {
                    <ChampTexte id="mo-code" libelle="Code" valeur=code requis=true erreur=erreur_de(erreurs, "mo-code")
                        aide="Lettres, chiffres, « _ », « - » et « . » ; il ne pourra plus être modifié."/>
                })}
                {(!creation).then(|| view! {
                    <p class="texte-attenue">"Code : "<strong>{move || code.get()}</strong>" (non modifiable)"</p>
                })}
                <ChampTexte id="mo-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "mo-libelle")/>
                <ChampTexte id="mo-court" libelle="Libellé court (facultatif)" valeur=court erreur=erreur_de(erreurs, "mo-court")/>
                <ChampTexte id="mo-couleur" libelle="Couleur (facultatif)" valeur=couleur erreur=erreur_de(erreurs, "mo-couleur")
                    aide="Au format #RRGGBB, par exemple #2F6FED."/>
                <ChampTexte id="mo-famille" libelle="Famille (facultatif)" valeur=famille erreur=erreur_de(erreurs, "mo-famille")/>
                <ChampTexte id="mo-national" libelle="Code national (facultatif)" valeur=national erreur=erreur_de(erreurs, "mo-national")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                {move || rien_a_changer.get().then(|| view! {
                    <Alerte niveau=Niveau::Info titre="Rien n'a été modifié.".to_string()/>
                })}
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

// ───────────────────────── Offre de l'année ─────────────────────────

#[component]
fn SectionOffre() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <section class="ra-section" aria-labelledby="mo-offre">
            <h2 id="mo-offre" class="vs-section-titre">"Offre de l'année"</h2>
            {move || match annees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : l'offre se rattache à une année."/>
                }.into_any(),
                Some(Ok(l)) => view! { <OffreAnnee annees=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn OffreAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let annee = RwSignal::new(defaut);
    let options: Vec<(String, String)> = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    let texte = RwSignal::new(String::new());
    let fermees = RwSignal::new(false);
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let fermer_ouvert = RwSignal::new(false);
    let cible = RwSignal::new(None::<OffreDto>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="mo-annee" libelle="Année scolaire" valeur=annee options=options/>
            <ChampTexte id="mo-offre-recherche" libelle="Rechercher (code ou libellé)" valeur=texte genre="search"/>
            <Case id="mo-fermees" libelle="Afficher aussi les offres fermées" coche=fermees/>
        </div>
        {move || match ressource.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'offre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune offre" message="Aucun enseignement n'est proposé pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let vues = filtrer_offres(&trier_offres(l), &texte.get(), fermees.get());
                if vues.is_empty() {
                    view! { <EtatVide titre="Aucun résultat" message="Aucune offre ne correspond (les offres fermées sont masquées par défaut)."/> }.into_any()
                } else {
                    view! { <TableauOffres offres=vues ecriture=ecriture cible=cible ouvert=fermer_ouvert/> }.into_any()
                }
            }
        }}
        {move || peut_fermer().get().then(|| view! { <DialogueFermeture ouvert=fermer_ouvert cible=cible ecriture=ecriture/> })}
    }
}

#[component]
fn TableauOffres(
    offres: Vec<OffreDto>,
    ecriture: Ecriture,
    cible: RwSignal<Option<OffreDto>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    let fermer_permis = peut_fermer();
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Offre d'enseignements de l'année"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Code"</th>
                        <th scope="col">"Enseignement"</th>
                        <th scope="col">"Modalité"</th>
                        <th scope="col">"Admission"</th>
                        <th scope="col">"Effectifs"</th>
                        <th scope="col">"État"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {offres.into_iter().map(|o| {
                        let (etat, ton) = etat_offre(&o);
                        let fermee = offre_fermee(&o);
                        let pleine = offre_pleine(&o);
                        let id = o.id;
                        let nom = o.libelle.clone();
                        let pour_fermer = o.clone();
                        let motif = o.ferme_motif.clone();
                        let etiquette_fermer = format!("Fermer l'offre {nom}");
                        let etiquette_rouvrir = format!("Rouvrir l'offre {nom}");
                        view! {
                            <tr>
                                <th scope="row">{o.code.clone()}</th>
                                <td>
                                    {o.libelle.clone()}
                                    <span class="texte-attenue">{format!(" — {}", libelle_public(&o.public_type))}</span>
                                    {o.hors_contrat.then(|| view! { <Badge libelle="Hors contrat"/> })}
                                </td>
                                <td>{libelle_modalite(&o.modalite)}</td>
                                <td>{libelle_admission(&o.admission)}</td>
                                <td>{resume_effectifs(&o)}{pleine.then(|| view! { <Badge libelle="Complète" ton=TonEtat::Avertissement/> })}</td>
                                <td>
                                    <Badge libelle=etat ton=ton/>
                                    {motif.map(|m| view! { <span class="texte-attenue">{format!(" Motif : {m}")}</span> })}
                                </td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        if fermee {
                                            let e = etiquette_rouvrir.clone();
                                            view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=e
                                                    on_click=Callback::new(move |_| {
                                                        ecriture.lancer(async move {
                                                            session::client().rouvrir_offre_structure(id).await?;
                                                            Ok("Offre rouverte.".to_string())
                                                        });
                                                    })>"Rouvrir"</Bouton>
                                            }.into_any()
                                        } else if fermer_permis.get() {
                                            let (e, o) = (etiquette_fermer.clone(), pour_fermer.clone());
                                            view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=e
                                                    on_click=Callback::new(move |_| { cible.set(Some(o.clone())); ouvert.set(true); })>"Fermer"</Bouton>
                                            }.into_any()
                                        } else {
                                            ().into_any()
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

/// Fermeture en deux temps : « Voir ce que cela change » (aperçu, rien n'est écrit), puis « Fermer l'offre ».
/// Toute modification du motif ou de la date invalide l'aperçu, comme pour la montée de classes.
#[component]
fn DialogueFermeture(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<OffreDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (motif, effet) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let apercu = RwSignal::new(None::<ApercuFermetureDto>);
    let verification = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        let _ = (motif.get(), effet.get());
        apercu.set(None);
    });
    Effect::new(move |_| {
        if ouvert.get() {
            return;
        }
        motif.set(String::new());
        effet.set(String::new());
        erreurs.set(Vec::new());
        echec.set(None);
    });
    let voir = move |_| {
        let Some(o) = cible.get_untracked() else {
            return;
        };
        match composer_fermeture(&motif.get_untracked(), &effet.get_untracked(), false) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                echec.set(None);
                verification.set(true);
                spawn_local(async move {
                    match session::client().fermer_offre_structure(o.id, &corps).await {
                        Ok(a) => apercu.set(Some(a)),
                        Err(e) => echec.set(Some(message_echec(e))),
                    }
                    verification.set(false);
                });
            }
        }
    };
    let fermer = move |_| {
        let Some(o) = cible.get_untracked() else {
            return;
        };
        if apercu.get_untracked().is_none() {
            return;
        }
        match composer_fermeture(&motif.get_untracked(), &effet.get_untracked(), true) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                ecriture.lancer(async move {
                    session::client()
                        .fermer_offre_structure(o.id, &corps)
                        .await?;
                    Ok("Offre fermée.".to_string())
                });
                ouvert.set(false);
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Fermer une offre d'enseignement" id="dlg-offre-fermer">
            <p>{move || cible.get().map(|o| format!("Offre : {} ({})", o.libelle, o.code)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ZoneTexte id="of-motif" libelle="Motif de la fermeture" valeur=motif requis=true erreur=erreur_de(erreurs, "of-motif")/>
                <ChampTexte id="of-effet" libelle="Date d'effet (facultatif)" valeur=effet genre="date" erreur=erreur_de(erreurs, "of-effet")
                    aide="Sans date, la fermeture prend effet immédiatement."/>
                {move || echec.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || apercu.get().map(|a| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Ce que la fermeture touche".to_string()>
                        <p>{phrase_apercu(&a)}</p>
                        <p>"Les familles concernées seront invitées à choisir un autre enseignement ; rien n'est supprimé."</p>
                    </Alerte>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Secondaire en_cours=verification on_click=Callback::new(voir)>"Voir ce que cela change"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(fermer)
                        desactive=Signal::derive(move || apercu.get().is_none())>"Fermer l'offre"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
