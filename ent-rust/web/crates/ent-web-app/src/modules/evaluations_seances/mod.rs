//! Évaluations, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits d'accompagnement »
//! (socle 21) : `/web/evaluations/seances` et les sections par évaluation de la page des rattrapages.
//!
//! Règles d'écran : **aucune note, aucun statut de résultat** (le surveillant constate « composé » ou « absent », la
//! note reste écrite par le professeur) ; **aucune donnée de santé** (un aménagement est un libellé fonctionnel, masqué
//! par le serveur quand le module santé est inactif) ; un sujet adapté n'est jamais visible des autres élèves ; les
//! rappels de la veille sont des nombres, jamais un nom. Droits et refus sont ceux du serveur.

pub mod modele;

use chrono::{Duration, NaiveDate};
use ent_types::evaluations_v4b::{
    ConflitAccompagnementDto, InscriptionDto, InscriptionProfesseurDto, PartagerSujetBody,
    PreparationDto, RappelSujetAdapteDto, SeanceDetailDto, SeanceRattrapageDto, SujetDto,
    SujetPartageAeshDto,
};
use ent_web_api::depot_fichier;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use self::modele::{
    corps_annulation, corps_constat, corps_inscription, corps_seance, corps_sujet, est_prevue,
    libelle_constat, libelle_etat, libelle_genre, phrase_horaire, GENRES,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::cahier::fichiers::{
    lire_fichier_choisi, ouvrir_adresse, FichierChoisi, Lecture,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

/// Organiser une séance (créer, annuler, inscrire, retirer) : mêmes droits que le serveur, pour l'affichage.
fn est_organisateur() -> Memo<bool> {
    let moteur = use_droits_moteur();
    Memo::new(move |_| {
        let m = moteur.get();
        m.a("absences.justifier") || m.a("notes.corriger")
    })
}

/// « Prénom Nom » d'un élève (le serveur décide de ce qui est visible).
#[component]
fn NomEleve(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_eleve(eleve).await });
    view! {
        {move || match fiche.get() {
            Some(Ok(f)) => format!("{} {}", f.prenom, f.nom),
            _ => "Élève".to_string(),
        }}
    }
}

fn plage(du: &str, au: &str) -> Option<(NaiveDate, NaiveDate)> {
    Some((
        NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d").ok()?,
        NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d").ok()?,
    ))
}

// ═══════════════════════════ Page des séances ═══════════════════════════

#[component]
pub fn PageSeances() -> impl IntoView {
    // Posées à la création : le premier chargement en dépend (§15, jamais rendu côté serveur).
    let j = aujourdhui();
    let du = RwSignal::new(j.format("%Y-%m-%d").to_string());
    let au = RwSignal::new((j + Duration::days(30)).format("%Y-%m-%d").to_string());
    let choisie = RwSignal::new(None::<Uuid>);
    let organise = est_organisateur();
    // Partagé : une création ou une annulation recharge la liste.
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Séances de rattrapage"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Séances de rattrapage".to_string()
            sous_titre="Organiser des séances collectives, suivre les présences, préparer les sujets adaptés.".to_string()
        />
        <div class="jvs-barre">
            <ChampTexte id="sea-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="sea-au" libelle="Au" valeur=au genre="date"/>
        </div>
        {move || organise.get().then(|| view! { <Creer version=version/> })}
        <Liste du=du au=au choisie=choisie version=version/>
        {move || choisie.get().map(|id| view! { <Detail id=id choisie=choisie version=version/> })}
        <Rappels/>
        <Conflits du=du au=au/>
        <SujetsAesh/>
    }
}

#[component]
fn Creer(version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let creer = move |_| match corps_seance(
        &jour.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
        &lieu.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .eva4b_creer_seance(&corps)
                .await
                .map(|_| "Séance créée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="sea-creer">
            <h2 id="sea-creer" class="vs-section-titre">"Organiser une séance"</h2>
            <p class="texte-attenue">"Vie scolaire ou direction. Les convocations s'inscrivent ensuite depuis la page des rattrapages de chaque évaluation."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="sea-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id="sea-debut" libelle="Début" valeur=debut genre="time" requis=true/>
            <ChampTexte id="sea-fin" libelle="Fin" valeur=fin genre="time" requis=true/>
            <ChampTexte id="sea-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer la séance"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Liste(
    du: RwSignal<String>,
    au: RwSignal<String>,
    choisie: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let p = plage(&du.get(), &au.get());
        async move {
            match p {
                Some((d, a)) => session::client().eva4b_seances(d, a).await,
                None => Ok(Vec::new()),
            }
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="sea-liste">
            <h2 id="sea-liste" class="vs-section-titre">"Séances"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des séances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune séance".to_string()>"Aucune séance sur cette période."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <LigneSeance s=s choisie=choisie/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneSeance(s: SeanceRattrapageDto, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = s.id;
    let ton = if est_prevue(&s) {
        TonEtat::Info
    } else {
        TonEtat::Neutre
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{date_longue(s.jour)}</strong>" "
                <Badge libelle=libelle_etat(&s.etat) ton=ton/>
            </p>
            <p class="texte-attenue">{phrase_horaire(s.debut, s.fin, s.lieu.as_deref())}</p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Detail(id: Uuid, choisie: RwSignal<Option<Uuid>>, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva4b_seance(id).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="sea-detail">
            <h2 id="sea-detail" class="vs-section-titre">"Séance ouverte"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la séance…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <ContenuDetail d=d ecriture=ecriture/> }.into_any(),
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(None))>"Fermer"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn ContenuDetail(d: SeanceDetailDto, ecriture: Ecriture) -> impl IntoView {
    let s = d.seance.clone();
    let prevue = est_prevue(&s);
    let (seance_id, version) = (s.id, s.version);
    let motif = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let annuler = move |_| match corps_annulation(version, &motif.get_untracked()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4b_annuler_seance(seance_id, &corps)
                    .await
                    .map(|_| "Séance annulée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let vide = d.inscriptions.is_empty();
    let organise = est_organisateur();
    view! {
        <p>
            <strong>{date_longue(s.jour)}</strong>" · "{phrase_horaire(s.debut, s.fin, s.lieu.as_deref())}" "
            <Badge libelle=libelle_etat(&s.etat) ton=TonEtat::Info/>
        </p>
        {d.amenagements_masques.then(|| view! {
            <p class="texte-attenue">"Les aménagements d'examen ne sont pas affichés : le module santé n'est pas actif."</p>
        })}
        {vide.then(|| view! { <p class="texte-attenue">"Aucun élève inscrit à cette séance."</p> })}
        <ul class="dis-personnes">
            {d.inscriptions.into_iter().map(|i| view! { <LigneInscription i=i prevue=prevue ecriture=ecriture/> }).collect_view()}
        </ul>
        {move || (prevue && organise.get()).then(|| view! {
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert.set(true))>"Annuler la séance"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Annuler la séance".to_string() id="sea-dialogue-annuler".to_string()>
                <ZoneTexte id="sea-motif".to_string() libelle="Motif (3 à 500 caractères)".to_string() valeur=motif requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(annuler)>"Annuler la séance"</Bouton>
                </div>
            </Dialogue>
        })}
    }
}

#[component]
fn LigneInscription(i: InscriptionDto, prevue: bool, ecriture: Ecriture) -> impl IntoView {
    let id = i.id;
    let constater = move |code: &'static str| {
        match corps_constat(code) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .eva4b_constater(id, &corps)
                    .await
                    .map(|()| "Constat enregistré.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        };
    };
    let organise = est_organisateur();
    let confirmation = RwSignal::new(false);
    // Le constat ne se pose qu'une fois.
    let a_constater = i.constat.is_none();
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva4b_retirer_inscription(id)
                .await
                .map(|()| "Élève retiré de la séance.".to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong><NomEleve eleve=i.eleve_id/></strong>
                " · "{i.titre_evaluation.clone()}
                {i.matiere.clone().map(|m| format!(" ({m})"))}
            </p>
            <p class="texte-attenue">
                {libelle_constat(i.constat.as_deref())}
                {if i.sujet_depose { " · sujet déposé" } else { " · aucun sujet déposé" }}
            </p>
            {(!i.amenagements.is_empty()).then(|| view! {
                <p class="texte-attenue">{format!("Aménagements : {}", i.amenagements.join(", "))}</p>
            })}
            {prevue.then(|| view! {
                <div class="dis-actions">
                    {a_constater.then(|| view! {
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| constater("compose"))>"Composé"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| constater("absent"))>"Absent"</Bouton>
                    })}
                    {move || organise.get().then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(true))>"Retirer de la séance"</Bouton>
                    })}
                </div>
                <Confirmation ouvert=confirmation id=format!("sea-ret-{id}") titre="Retirer l'élève de la séance ?".to_string()
                    message="La convocation reste, mais l'élève ne sera plus attendu à cette séance.".to_string()
                    libelle_confirmer="Retirer" libelle_annuler="Retour" danger=true
                    on_confirmer=Callback::new(retirer)/>
            })}
        </li>
    }
}

#[component]
fn Rappels() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva4b_rappels().await });
    view! {
        <section class="ra-section" aria-labelledby="sea-rappels">
            <h2 id="sea-rappels" class="vs-section-titre">"Sujets adaptés à joindre"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des rappels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun sujet adapté en attente pour demain."</p> }.into_any(),
                Some(Ok(l)) => view! { <ListeRappels l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeRappels(l: Vec<RappelSujetAdapteDto>) -> impl IntoView {
    view! {
        {l.into_iter().map(|r| view! {
            <Alerte niveau=Niveau::Avertissement titre=r.titre_evaluation>
                <p>{r.message}</p>
                <p class="texte-attenue">{date_longue(r.date_eval)}</p>
            </Alerte>
        }).collect_view()}
    }
}

#[component]
fn Conflits(du: RwSignal<String>, au: RwSignal<String>) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let p = plage(&du.get(), &au.get());
        async move {
            match p {
                Some((d, a)) => session::client().eva4b_conflits(d, a).await,
                None => Ok(Vec::new()),
            }
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="sea-conflits">
            <h2 id="sea-conflits" class="vs-section-titre">"Conflits d'accompagnement"</h2>
            <p class="texte-attenue">"Deux évaluations simultanées d'élèves accompagnés par le même AESH (31 jours au plus)."</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des conflits…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun conflit."</p> }.into_any(),
                Some(Ok(l)) => view! { <ListeConflits l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeConflits(l: Vec<ConflitAccompagnementDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|c| view! {
                <li class="dis-personne">
                    <p><strong>{date_longue(c.date)}</strong></p>
                    <p>{c.message}</p>
                    <p class="texte-attenue">{format!("{} et {}", phrase_horaire(c.a.debut, c.a.fin, None), phrase_horaire(c.b.debut, c.b.fin, None))}</p>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
pub(crate) fn SujetsAesh(
    /// Sur la page de l'accompagnant, la section ne s'affiche que s'il y a un sujet à lire.
    #[prop(optional)]
    seulement_si_rempli: bool,
) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva4b_sujets_aesh().await });
    let cachee =
        move || seulement_si_rempli && !matches!(donnees.get(), Some(Ok(ref l)) if !l.is_empty());
    move || {
        (!cachee()).then(|| view! {
        <section class="ra-section" aria-labelledby="sea-aesh">
            <h2 id="sea-aesh" class="vs-section-titre">"Sujets partagés avec moi (AESH)"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des sujets partagés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun sujet partagé."</p> }.into_any(),
                Some(Ok(l)) => view! { <ListeSujetsAesh l=l/> }.into_any(),
            }}
        </section>
    })
    }
}

#[component]
fn ListeSujetsAesh(l: Vec<SujetPartageAeshDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|s| {
                let sujet = s.sujet_id;
                view! {
                    <li class="dis-personne">
                        <p><strong>{s.titre_evaluation}</strong>" · "{date_longue(s.date_eval)}</p>
                        <p class="texte-attenue"><NomEleve eleve=s.eleve_id/>" · "{s.nom}</p>
                        <LienSujet sujet=sujet/>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Bouton qui demande une adresse signée courte au serveur puis l'ouvre.
#[component]
fn LienSujet(sujet: Uuid) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let ouvrir = move |_| {
        spawn_local(async move {
            match session::client().eva4b_lien_sujet(sujet).await {
                Ok(l) => {
                    if let Err(m) = ouvrir_adresse(&session::client().adresse_signee(&l.url)) {
                        erreur.set(Some(m));
                    }
                }
                Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
            }
        });
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir)>"Télécharger le sujet"</Bouton>
        </div>
        {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
    }
}

// ═══════════════════════════ Sections par évaluation ═══════════════════════════

/// Suivi des séances, préparation et sujets d'une évaluation (page des rattrapages).
#[component]
pub fn SectionsEvaluation(evaluation: Uuid) -> impl IntoView {
    view! {
        <Suivi evaluation=evaluation/>
        <Preparation evaluation=evaluation/>
        <Sujets evaluation=evaluation/>
    }
}

#[component]
fn Suivi(evaluation: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session::client()
            .eva4b_inscriptions_evaluation(evaluation)
            .await
    });
    view! {
        <section class="ra-section" aria-labelledby="sui-titre">
            <h2 id="sui-titre" class="vs-section-titre">"Suivi des séances de rattrapage"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève inscrit à une séance pour cette évaluation."</p> }.into_any(),
                Some(Ok(l)) => view! { <ListeSuivi l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeSuivi(l: Vec<InscriptionProfesseurDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|i| view! {
                <li class="dis-personne">
                    <p><strong><NomEleve eleve=i.eleve_id/></strong>" · "{date_longue(i.jour)}" à "{i.debut.format("%H:%M").to_string()}</p>
                    <p class="texte-attenue">{libelle_constat(i.constat.as_deref())}</p>
                    {i.a_corriger.then(|| view! { <p><Badge libelle="À corriger : la note n'est pas encore saisie" ton=TonEtat::Avertissement/></p> })}
                    {i.reconvocation_proposee.then(|| view! { <p class="texte-attenue">"Absent aussi au rattrapage : constatez l'absence puis convoquez de nouveau."</p> })}
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Preparation(evaluation: Uuid) -> impl IntoView {
    let donnees =
        LocalResource::new(
            move || async move { session::client().eva4b_preparation(evaluation).await },
        );
    view! {
        <section class="ra-section" aria-labelledby="prep-titre">
            <h2 id="prep-titre" class="vs-section-titre">"Préparer l'évaluation"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la préparation…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <ContenuPreparation p=p/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuPreparation(p: PreparationDto) -> impl IntoView {
    let vide = p.comptes.is_empty() && p.sujets_adaptes.is_empty();
    view! {
        {vide.then(|| view! { <p class="texte-attenue">"Aucun aménagement à préparer."</p> })}
        <ul>
            {p.comptes.iter().map(|c| view! { <li>{format!("{} : {} élève(s)", c.libelle, c.eleves)}</li> }).collect_view()}
        </ul>
        {(p.eleves_accompagnes > 0).then(|| view! {
            <p class="texte-attenue">{format!("{} élève(s) accompagné(s) par un AESH ce jour-là.", p.eleves_accompagnes)}</p>
        })}
        {(!p.sujets_adaptes.is_empty()).then(|| view! {
            <h3>"Sujets adaptés attendus"</h3>
            <ul>
                {p.sujets_adaptes.iter().map(|s| view! {
                    <li>
                        <NomEleve eleve=s.eleve_id/>" : "{s.amenagements.join(", ")}
                        {if s.sujet_joint { " · sujet joint" } else { " · aucun sujet joint" }}
                    </li>
                }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn Sujets(evaluation: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva4b_sujets(evaluation).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="suj-titre">
            <h2 id="suj-titre" class="vs-section-titre">"Sujets"</h2>
            <p class="texte-attenue">"Un sujet adapté n'est jamais visible des autres élèves ; un sujet de rattrapage n'est lisible du surveillant que le jour de la séance."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des sujets…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun sujet déposé."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <LigneSujet s=s ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Deposer evaluation=evaluation ecriture=ecriture/>
        </section>
    }
}

#[component]
fn LigneSujet(s: SujetDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva4b_retirer_sujet(id)
                .await
                .map(|()| "Sujet retiré.".to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p><strong>{s.nom.clone()}</strong>" "<Badge libelle=libelle_genre(&s.genre) ton=TonEtat::Info/></p>
            <p class="texte-attenue">{format!("{} Ko", (s.taille_octets + 1023) / 1024)}</p>
            {(!s.eleves.is_empty()).then(|| view! {
                <p class="texte-attenue">"Destiné à : "{s.eleves.iter().map(|e| view! { <NomEleve eleve=*e/>", " }).collect_view()}</p>
            })}
            <LienSujet sujet=id/>
            <Partages sujet=id ecriture=ecriture/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer le sujet"</Bouton>
            </div>
        </li>
    }
}

/// EVA-267 : partager le sujet avec l'AESH qui accompagne l'élève, ou retirer le partage.
#[component]
fn Partages(sujet: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let montrer = ouvert.get();
        async move {
            if !montrer {
                return Ok(Vec::new());
            }
            session::client().eva4b_partages_possibles(sujet).await
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Partager avec l'AESH"</Bouton>
        {move || ouvert.get().then(|| match liste.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève concerné n'a d'accompagnant à cette date."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|p| {
                        let (eleve_id, aesh_user_id, partage) = (p.eleve_id, p.aesh_user_id, p.partage_id);
                        let libelle = if partage.is_some() { "Retirer le partage" } else { "Partager" };
                        view! {
                            <li class="dis-personne">
                                {format!("{} : {}", p.eleve, p.aesh)}" "
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        let c = session::client();
                                        match partage {
                                            Some(id) => c.eva4b_retirer_partage(id).await.map(|()| "Partage retiré.".to_string()),
                                            None => c.eva4b_partager(sujet, &PartagerSujetBody { eleve_id, aesh_user_id }).await.map(|()| "Sujet partagé.".to_string()),
                                        }
                                    });
                                })>{libelle}</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

#[component]
fn Deposer(evaluation: Uuid, ecriture: Ecriture) -> impl IntoView {
    let genre = RwSignal::new("commun".to_string());
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let err_fichier = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => fichier.set(None),
                Lecture::Fichier(f) => {
                    err_fichier.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    input.set_value("");
                    err_fichier.set(Some(m));
                }
            }
        });
    };
    let ajouter = Callback::new(move |(id, nom): (Uuid, String)| {
        eleves.update(|l| {
            if !l.iter().any(|(i, _)| *i == id) {
                l.push((id, nom));
            }
        });
    });
    let deposer = move |_| {
        let Some(f) = fichier.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Choisissez le fichier du sujet.".to_string()));
            return;
        };
        let ids: Vec<Uuid> = eleves.get_untracked().iter().map(|(i, _)| *i).collect();
        let depot = depot_fichier(&f.nom, &f.mime, &f.octets);
        match corps_sujet(
            &genre.get_untracked(),
            &ids,
            &depot.nom,
            &depot.mime_type,
            depot.contenu_base64,
        ) {
            Ok(corps) => {
                let input = champ.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .eva4b_deposer_sujet(evaluation, &corps)
                        .await
                        .map(|_| {
                            let _ = fichier.try_set(None);
                            let _ = eleves.try_set(Vec::new());
                            if let Some(input) = input {
                                input.set_value("");
                            }
                            "Sujet déposé.".to_string()
                        })
                });
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let options: Vec<(String, String)> = GENRES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <h3>"Déposer un sujet"</h3>
        <Selection id="suj-genre" libelle="Genre" valeur=genre options=options/>
        {move || (genre.get() == "adapte").then(|| view! {
            <RechercheEleve id="suj-eleve-q" libelle="Élèves destinataires (nom, prénom ou classe)" action="Destiner à" on_choisir=ajouter/>
            <ul class="dis-personnes">
                {move || eleves.get().into_iter().map(|(id, nom)| view! {
                    <li class="dis-personne">
                        {nom}" "
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleves.update(|v| v.retain(|(i, _)| *i != id)))>"Retirer"</Bouton>
                    </li>
                }).collect_view()}
            </ul>
        })}
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="suj-fichier">"Fichier du sujet"</label>
            <input id="suj-fichier" class="ui-champ__controle" type="file" node_ref=champ on:change=choisir/>
            {move || err_fichier.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {move || fichier.get().map(|f| view! { <p class="ui-champ__aide">{format!("Fichier choisi : {}", f.nom)}</p> })}
        </div>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(deposer)>"Déposer le sujet"</Bouton>
        </div>
    }
}

// ═══════════════════════════ Inscrire une convocation à une séance ═══════════════════════════

/// Depuis une convocation en cours : l'inscrire à une séance prévue dans les 60 jours.
#[component]
pub fn InscrireSeance(rattrapage: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let seance = RwSignal::new(String::new());
    let liste = LocalResource::new(move || async move {
        let j = aujourdhui();
        session::client()
            .eva4b_seances(j, j + Duration::days(60))
            .await
    });
    let inscrire = move |_| match Uuid::parse_str(&seance.get_untracked()) {
        Ok(s) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4b_inscrire(s, &corps_inscription(rattrapage))
                    .await
                    .map(|_| "Élève inscrit à la séance.".to_string())
            });
        }
        Err(_) => ecriture
            .erreur
            .set(Some("Choisissez une séance.".to_string())),
    };
    let organise = est_organisateur();
    view! {
        {move || organise.get().then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Inscrire à une séance"</Bouton>
        })}
        <Dialogue ouvert=ouvert titre="Inscrire à une séance de rattrapage".to_string() id=format!("ins-seance-{rattrapage}")>
            <p class="texte-attenue">"La convocation prend le jour, l'heure et le lieu de la séance ; le déplacement est tracé."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des séances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.into_iter().filter(est_prevue).map(|s| {
                            (s.id.to_string(), format!("{} · {}", date_longue(s.jour), phrase_horaire(s.debut, s.fin, s.lieu.as_deref())))
                        }))
                        .collect();
                    view! { <Selection id=format!("ins-seance-sel-{rattrapage}") libelle="Séance" valeur=seance options=options/> }.into_any()
                }
            }}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(inscrire)>"Inscrire"</Bouton>
            </div>
        </Dialogue>
    }
}
