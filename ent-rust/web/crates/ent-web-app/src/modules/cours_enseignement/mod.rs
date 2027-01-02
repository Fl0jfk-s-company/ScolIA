//! Cours d'enseignement (socle 5, lot S4) : `/web/referentiel/cours`. Ce qui est enseigné à quelle classe ou à quel
//! groupe, les cours sans professeur, la pose d'un professeur sur un cours et la fermeture d'un cours. Routes
//! `/structure/cours*` d'`ent-api` : droits (`referentiel.lire` pour la liste, `referentiel.gerer` pour le détail et les
//! écritures), vacance et effet d'une fermeture sont décidés par le serveur. La modification d'un cours reste à écrire.

mod creation;
mod generation;
mod membres;
pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_cours::{CoursDto, PourvoirCoursDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use creation::DialogueNouveauCours;
use generation::{Barrettes, GenerationCours};
use modele::{
    alertes_reprise, composer_fermeture, cours_ferme, etat_cours, filtrer_cours, libelle_heures,
    libelle_source, message_fermeture, resume_cours, ErreurChamp, Noms,
};

pub const ADRESSE: &str = "/web/referentiel/cours";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageCours() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Cours d'enseignement"/>
        <EnTeteReferentiel
            titre="Cours d'enseignement"
            sous_titre="Ce qui est enseigné à chaque classe ou groupe, et par qui."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : les cours se rattachent à une année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <CoursAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn CoursAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let gerer = peut_gerer();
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
    let (texte, vacants, fermes, a_verifier) = (
        RwSignal::new(String::new()),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        let (v, f) = (vacants.get(), fermes.get());
        async move { session::client().cours_structure(id, v, f).await }
    });
    // Noms des professeurs : annuaire du personnel (100 au plus) ; l'écran n'en a besoin qu'avec le droit de gestion.
    let noms = LocalResource::new(move || {
        let g = gerer.get();
        async move {
            if g {
                session::client()
                    .chercher_personnel("")
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        }
    });
    let reprise = LocalResource::new(move || {
        let g = gerer.get();
        async move {
            if g {
                session::client().reprise_cours().await.ok()
            } else {
                None
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        ressource.refetch();
        reprise.refetch();
    }));
    let cible = RwSignal::new(None::<CoursDto>);
    let a_part = RwSignal::new(false);
    let cours_a_part = Signal::derive(move || {
        cible
            .get()
            .map(|c| (c.id, format!("{} — {}", c.cible_code, c.libelle)))
    });
    let nouveau_ouvert = RwSignal::new(false);
    let (detail_ouvert, pourvoir_ouvert, fermer_ouvert) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton on_click=Callback::new(move |_| nouveau_ouvert.set(true))>"Ajouter un cours"</Bouton>
            </div>
            <DialogueNouveauCours ouvert=nouveau_ouvert annee=annee ecriture=ecriture/>
        })}
        {move || reprise.get().flatten().map(|r| {
            let lignes = alertes_reprise(&r);
            (!lignes.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="À traiter dans les cours".to_string()>
                    <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                </Alerte>
            })
        })}
        <div class="ra-formulaire mo-filtres">
            <Selection id="co-annee" libelle="Année scolaire" valeur=annee options=options/>
            <ChampTexte id="co-recherche" libelle="Rechercher (cours, classe ou groupe)" valeur=texte genre="search"/>
            <Case id="co-vacants" libelle="Seulement les cours sans professeur" coche=vacants/>
            <Case id="co-fermes" libelle="Afficher aussi les cours fermés" coche=fermes/>
            <Case id="co-verifier" libelle="Seulement les cours repris à vérifier" coche=a_verifier/>
        </div>
        {move || match ressource.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des cours…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun cours" message="Aucun cours ne correspond à ces critères pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let total = l.len();
                let vus = filtrer_cours(&l, &texte.get(), a_verifier.get());
                let resume = resume_cours(vus.len(), total);
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    <TableauCours cours=vus cible=cible detail=detail_ouvert pourvoir=pourvoir_ouvert fermer=fermer_ouvert a_part=a_part/>
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| {
            let choisie = Signal::derive(move || annee.get().parse::<Uuid>().ok());
            view! {
                <GenerationCours annee=choisie ecriture=ecriture/>
                {move || ressource.get().and_then(Result::ok).map(|l| {
                    let ouverts: Vec<_> = l.into_iter().filter(|c| !cours_ferme(c)).collect();
                    view! { <Barrettes annee=choisie cours=ouverts ecriture=ecriture/> }
                })}
            }
        })}
        {move || gerer.get().then(|| view! {
            <DialogueProfesseurs ouvert=detail_ouvert cible=cible noms=noms/>
            <DialoguePourvoir ouvert=pourvoir_ouvert cible=cible noms=noms ecriture=ecriture/>
            <DialogueFermer ouvert=fermer_ouvert cible=cible ecriture=ecriture/>
            <membres::DialogueElevesAPart ouvert=a_part cours=cours_a_part/>
        })}
    }
}

#[component]
fn TableauCours(
    cours: Vec<CoursDto>,
    cible: RwSignal<Option<CoursDto>>,
    detail: RwSignal<bool>,
    pourvoir: RwSignal<bool>,
    fermer: RwSignal<bool>,
    a_part: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    if cours.is_empty() {
        return view! { <EtatVide titre="Aucun résultat" message="Aucun cours ne correspond à la recherche."/> }.into_any();
    }
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Cours de l'année"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Classe ou groupe"</th>
                        <th scope="col">"Cours"</th>
                        <th scope="col">"Horaire"</th>
                        <th scope="col">"Professeurs"</th>
                        <th scope="col">"État"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {cours.into_iter().map(|c| {
                        let (etat, ton) = etat_cours(&c);
                        let ferme = cours_ferme(&c);
                        let nom = c.libelle.clone();
                        let (c1, c2, c3, c4) = (c.clone(), c.clone(), c.clone(), c.clone());
                        let e4 = format!("Ajouter ou retirer des élèves du cours {nom}");
                        let (e1, e2, e3) = (
                            format!("Voir les professeurs du cours {nom}"),
                            format!("Poser un professeur sur le cours {nom}"),
                            format!("Fermer le cours {nom}"),
                        );
                        view! {
                            <tr>
                                <th scope="row">{c.cible_code.clone()}</th>
                                <td>
                                    {c.libelle.clone()}
                                    <span class="texte-attenue">{format!(" — {}", libelle_source(&c.source))}</span>
                                    {c.a_verifier.then(|| view! { <Badge libelle="À vérifier" ton=TonEtat::Avertissement/> })}
                                </td>
                                <td>{libelle_heures(c.heures_hebdo)}{c.semaines.clone().map(|s| view! { <span class="texte-attenue">{format!(" ({s})")}</span> })}</td>
                                <td>{c.nb_services}</td>
                                <td><Badge libelle=etat ton=ton/></td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let (c1, c2, c3, c4) = (c1.clone(), c2.clone(), c3.clone(), c4.clone());
                                        let e4 = e4.clone();
                                        let (e1, e2, e3) = (e1.clone(), e2.clone(), e3.clone());
                                        view! {
                                            <Bouton variante=Variante::Discret libelle_accessible=e1
                                                on_click=Callback::new(move |_| { cible.set(Some(c1.clone())); detail.set(true); })>"Professeurs"</Bouton>
                                            <Bouton variante=Variante::Discret libelle_accessible=e4
                                                on_click=Callback::new(move |_| { cible.set(Some(c4.clone())); a_part.set(true); })>"Élèves à part"</Bouton>
                                            {(!ferme).then(|| view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=e2
                                                    on_click=Callback::new(move |_| { cible.set(Some(c2.clone())); pourvoir.set(true); })>"Poser un professeur"</Bouton>
                                                <Bouton variante=Variante::Discret libelle_accessible=e3
                                                    on_click=Callback::new(move |_| { cible.set(Some(c3.clone())); fermer.set(true); })>"Fermer"</Bouton>
                                            })}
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

#[component]
fn DialogueProfesseurs(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<CoursDto>>,
    noms: LocalResource<Vec<ent_types::referentiel_admin::PersonnelDto>>,
) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let c = cible.get();
        let o = ouvert.get();
        async move {
            match (o, c) {
                (true, Some(c)) => Some(session::client().cours_detail(c.id).await),
                _ => None,
            }
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Professeurs du cours" id="dlg-cours-professeurs">
            <p>{move || cible.get().map(|c| format!("{} — {}", c.cible_code, c.libelle)).unwrap_or_default()}</p>
            {move || match detail.get().flatten() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
                }.into_any(),
                Some(Ok(d)) if d.services.is_empty() => view! {
                    <EtatVide titre="Aucun professeur" message="Ce cours n'a pas encore de professeur."/>
                }.into_any(),
                Some(Ok(d)) => {
                    let annuaire = Noms::depuis_annuaire(&noms.get().unwrap_or_default());
                    view! {
                        <ul class="ui-liste">
                            {d.services.into_iter().map(|s| view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__titre">{annuaire.nom(s.prof_user_id)}</span>
                                    {s.professeur_principal.then(|| view! { <Badge libelle="Professeur principal" ton=TonEtat::Info/> })}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn DialoguePourvoir(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<CoursDto>>,
    noms: LocalResource<Vec<ent_types::referentiel_admin::PersonnelDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let droits = crate::noyau::coquille::use_droits_moteur();
    let prof = RwSignal::new(String::new());
    let principal = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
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
            prof.set(String::new());
            principal.set(false);
            erreurs.set(Vec::new());
        }
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = cible.get_untracked() else {
            return;
        };
        let Ok(prof_user_id) = prof.get_untracked().parse::<Uuid>() else {
            erreurs.set(vec![("cp-prof", "Choisissez un professeur.".to_string())]);
            return;
        };
        erreurs.set(Vec::new());
        let corps = PourvoirCoursDto {
            prof_user_id,
            professeur_principal: principal.get_untracked(),
        };
        envoye.set(true);
        let a_valider =
            corps.professeur_principal && !droits.get_untracked().a_etablissement("missions.gerer");
        ecriture.lancer(async move {
            session::client().pourvoir_cours(c.id, &corps).await?;
            let suite = if a_valider { " La nomination de professeur principal, qui ouvre les dossiers de la classe, reste à valider par une personne habilitée (Personnels, missions)." } else { "" };
            Ok(format!("Professeur posé sur le cours.{suite}"))
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Poser un professeur sur un cours" id="dlg-cours-pourvoir">
            <p>{move || cible.get().map(|c| format!("{} — {}", c.cible_code, c.libelle)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                {move || {
                    let mut options = vec![(String::new(), "Choisir un professeur".to_string())];
                    options.extend(noms.get().unwrap_or_default().into_iter().map(|p| (p.user_id.to_string(), p.label)));
                    view! { <Selection id="cp-prof" libelle="Professeur" valeur=prof options=options requis=true erreur=erreur_de(erreurs, "cp-prof")/> }
                }}
                {move || cible.get().is_some_and(|c| c.classe_id.is_some()).then(|| view! {
                    <Case id="cp-principal" libelle="Professeur principal de la classe (remplace le précédent)" coche=principal/>
                })}
                <p class="texte-attenue">"La liste montre les 100 premières personnes de l'annuaire du personnel."</p>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Poser"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueFermer(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<CoursDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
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
            date.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = cible.get_untracked() else {
            return;
        };
        match composer_fermeture(&date.get_untracked(), c.ouvert_le) {
            Err(e) => erreurs.set(e),
            Ok(d) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    let r = session::client().fermer_cours(c.id, d).await?;
                    Ok(message_fermeture(r.creneaux_touches))
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Fermer un cours" id="dlg-cours-fermer">
            <p>{move || cible.get().map(|c| format!("{} — {}", c.cible_code, c.libelle)).unwrap_or_default()}</p>
            <p class="texte-attenue">"Un cours fermé n'est pas supprimé : son historique reste. Les créneaux d'emploi du temps qui le visent encore sont signalés après la fermeture."</p>
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="cf-date" libelle="Fermé à la date du" valeur=date genre="date" requis=true erreur=erreur_de(erreurs, "cf-date")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Fermer le cours"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
