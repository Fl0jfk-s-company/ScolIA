//! **Enseignements externes et contrôle du baccalauréat** (socle 21, lot V16 ; `21_EVALUATIONS.md`, EVA-242,
//! EVA-280, R-V36, R-V45, R-29).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Moyennes externes attendues, relance de l'organisme, journal | `/web/evaluations/externes` | direction (`notes.corriger`) et secrétariat (`livrets.exporter`) ; modifier : direction |
//! | Contrôle des moyennes annuelles du baccalauréat | `/web/evaluations/controle-bac` | direction, professeur principal |
//!
//! Règles d'écran : **ScolIA n'écrit jamais à l'organisme** (D-013) : le message est préparé, relu, envoyé par la
//! personne avec son propre outil, puis tracé ; le contrôle du baccalauréat est une lecture qui ne bloque rien (le
//! remède est l'évaluation de remplacement, R-29) ; aucun identifiant n'est affiché ; aucune page n'est bloquée côté
//! client sur l'absence d'un droit (le serveur répond 403, `ErreurChargement` l'affiche).

mod eleve;
pub mod modele;
mod modele_eleve;

pub use eleve::PageExternesEleve;
pub use modele_eleve::points;

use std::collections::HashMap;

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v16::{ControleBacDto, MoyenneAttendueDto};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};
use modele::{
    corps_modification, corps_relance, libelle_canal, libelle_etat, libelle_niveau_bac,
    libelle_remplacement, manques_par_eleve, options_canaux, phrase_arret, phrase_attendue,
    phrase_bac, phrase_totaux, relancable,
};

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .filter(|p| p.periode_annee_id.is_some())
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.iter().rev().find(|p| p.periode_annee_id.is_some()))
        .and_then(|p| p.periode_annee_id)
        .map(|id| id.to_string())
        .unwrap_or_default()
}

/// Charge les classes et les périodes, puis laisse choisir (même squelette pour les deux écrans).
#[component]
fn ChoixClassePeriode(
    prefixe: &'static str,
    #[prop(into)] message_vide: String,
    rendu: Callback<(Uuid, Uuid), AnyView>,
) -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let classes = client.classes(aujourdhui()).await?;
        let periodes = client.periodes_notes().await?;
        Ok::<_, ApiError>((classes, periodes))
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des classes et des périodes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((c, _))) if c.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Aucune classe n'est visible pour vous."/>
            }.into_any(),
            Some(Ok((_, p))) if p.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok((c, p))) => view! {
                <Choix prefixe=prefixe classes=c periodes=p message_vide=message_vide.clone() rendu=rendu/>
            }.into_any(),
        }}
    }
}

#[component]
fn Choix(
    prefixe: &'static str,
    classes: Vec<ClasseApi>,
    periodes: Vec<PeriodeNotesDto>,
    message_vide: String,
    rendu: Callback<(Uuid, Uuid), AnyView>,
) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let options_classes: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une classe…".to_string()))
            .chain(
                classes
                    .iter()
                    .map(|c| (c.id.to_string(), c.libelle.clone())),
            )
            .collect();
    // Les routes V16 attendent la période de l'ANNÉE (`ent_periode`), pas la période de notes.
    let options_periodes: Vec<(String, String)> = periodes
        .iter()
        .filter_map(|p| Some((p.periode_annee_id?.to_string(), p.libelle.clone())))
        .collect();
    view! {
        <div class="eve-ligne">
            <Selection id=format!("{prefixe}-classe") libelle="Classe".to_string() valeur=classe options=options_classes/>
            <Selection id=format!("{prefixe}-periode") libelle="Période".to_string() valeur=periode options=options_periodes/>
        </div>
        {move || match (Uuid::parse_str(&classe.get()).ok(), Uuid::parse_str(&periode.get()).ok()) {
            (Some(c), Some(p)) => rendu.run((c, p)),
            _ => view! { <EtatVide titre="Choisissez une classe" message=message_vide.clone()/> }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Moyennes externes attendues ═══════════════════════════════════

#[component]
pub fn PageExternes() -> impl IntoView {
    let rendu = Callback::new(|(classe, periode): (Uuid, Uuid)| {
        view! { <ZoneAttendues classe=classe periode=periode/> }.into_any()
    });
    view! {
        <Title text="Enseignements externes"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Enseignements externes".to_string()
            sous_titre="Suivre les moyennes que les organismes doivent rendre (CNED, conservatoire, sport-études…) et relancer à temps.".to_string()
        />
        <p><a href=eleve::ADRESSE>"Résultats et enseignements d'un élève venus d'ailleurs"</a></p>
        <p class="texte-attenue">
            "ScolIA n'écrit jamais à l'organisme : le message est préparé ici, relu et envoyé par vous avec votre messagerie \
             ou votre téléphone, puis tracé."
        </p>
        <ChoixClassePeriode
            prefixe="eve"
            message_vide="Les moyennes externes attendues se suivent pour une classe et une période."
            rendu=rendu
        />
    }
}

#[component]
fn ZoneAttendues(classe: Uuid, periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async move { session::client().eva16_attendues(classe, periode).await }
    });
    let choisie = RwSignal::new(None::<MoyenneAttendueDto>);
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des moyennes attendues…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(d)) => {
                let arret = phrase_arret(&d);
                let totaux = phrase_totaux(&d);
                let lignes = d.attendues.clone();
                view! {
                    <section class="classe-section" aria-labelledby="eve-attendues">
                        <h2 id="eve-attendues">"Moyennes attendues"</h2>
                        <p>{arret}</p>
                        <p>{totaux}</p>
                        {if lignes.is_empty() {
                            ().into_any()
                        } else {
                            view! { <TableAttendues lignes=lignes choisie=choisie/> }.into_any()
                        }}
                    </section>
                }.into_any()
            }
        }}
        {move || choisie.get().map(|a| view! { <EnseignementChoisi a=a periode=periode version=version choisie=choisie/> })}
    }
}

#[component]
fn TableAttendues(
    lignes: Vec<MoyenneAttendueDto>,
    choisie: RwSignal<Option<MoyenneAttendueDto>>,
) -> impl IntoView {
    view! {
        <table class="ui-tableau eve-tableau">
            <caption class="ui-sr">"Enseignements externes de la classe et état de leur moyenne"</caption>
            <thead>
                <tr>
                    <th scope="col">"Élève"</th>
                    <th scope="col">"Matière"</th>
                    <th scope="col">"Organisme"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Dernière relance"</th>
                    <th scope="col"><span class="ui-sr">"Actions"</span></th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|a| {
                    let ton = if a.en_retard {
                        TonEtat::Mal
                    } else if a.a_relancer {
                        TonEtat::Avertissement
                    } else if a.etat == "saisie" {
                        TonEtat::Ok
                    } else {
                        TonEtat::Info
                    };
                    let libelle_etat_ligne = if a.en_retard {
                        "En retard".to_string()
                    } else if a.a_relancer {
                        "À relancer".to_string()
                    } else {
                        libelle_etat(&a.etat).to_string()
                    };
                    let relance = match (a.derniere_relance_le, a.derniere_relance_canal.as_deref()) {
                        (Some(le), Some(canal)) => format!("{} ({})", date_heure_paris(le), libelle_canal(canal)),
                        (Some(le), None) => date_heure_paris(le),
                        _ => "Aucune".to_string(),
                    };
                    let organisme = a.organisme_libelle.clone().unwrap_or_else(|| a.organisme.clone());
                    let nom = format!("{} {}", a.eleve_prenom, a.eleve_nom);
                    let phrase = phrase_attendue(&a);
                    let peut = relancable(&a);
                    let ligne = a.clone();
                    view! {
                        <tr>
                            <th scope="row">{nom}</th>
                            <td>{a.matiere.clone()}</td>
                            <td>{organisme}</td>
                            <td><Badge libelle=libelle_etat_ligne ton=ton/></td>
                            <td>{relance}</td>
                            <td>
                                <Bouton
                                    variante=Variante::Secondaire
                                    on_click=Callback::new(move |_| choisie.set(Some(ligne.clone())))
                                >
                                    <span class="ui-sr">{phrase}". "</span>
                                    {if peut { "Relancer ou suivre" } else { "Suivre" }}
                                </Bouton>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn EnseignementChoisi(
    a: MoyenneAttendueDto,
    periode: Uuid,
    version: RwSignal<u32>,
    choisie: RwSignal<Option<MoyenneAttendueDto>>,
) -> impl IntoView {
    let id = a.enseignement_externe_id;
    let titre = format!(
        "{} {} — {} ({})",
        a.eleve_prenom,
        a.eleve_nom,
        a.matiere,
        a.organisme_libelle.as_deref().unwrap_or(&a.organisme)
    );
    let moteur = use_droits_moteur();
    let relancable_ici = relancable(&a);
    let referent = a.referent.clone();
    view! {
        <section class="classe-section" aria-labelledby="eve-choisi">
            <h2 id="eve-choisi" tabindex="-1">{titre}</h2>
            {referent.map(|r| view! { <p>{format!("Référent à l'organisme : {r}")}</p> })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(None))>
                "Fermer ce suivi"
            </Bouton>
            {relancable_ici.then(|| view! { <Relance id=id periode=periode version=version/> })}
            <Historique id=id version=version/>
            {move || moteur.get().a("periodes.verrouiller").then(|| view! { <Modifier id=id version=version/> })}
        </section>
    }
}

#[component]
fn Relance(id: Uuid, periode: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let prepare = LocalResource::new(move || async move {
        session::client().eva16_relance_preparee(id, periode).await
    });
    let canal = RwSignal::new("courriel".to_string());
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let tracer =
        move |_| match corps_relance(periode, &canal.get_untracked(), &message.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva16_tracer_relance(id, &corps).await?;
                    Ok("Relance tracée.".to_string())
                });
            }
        };
    view! {
        <h3>"Relancer l'organisme"</h3>
        {move || match prepare.get() {
            None => view! { <Squelette lignes=3 libelle="Préparation du message…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prepare.refetch())/>
            }.into_any(),
            Some(Ok(p)) => {
                let destinataire = p.destinataire.clone().unwrap_or_else(|| "Destinataire non renseigné : voir le référent ou l'organisme.".to_string());
                view! {
                    <p>{format!("Pour le {}.", date_longue(p.echeance))}</p>
                    <p><strong>"Destinataire : "</strong>{destinataire}</p>
                    <p><strong>"Objet : "</strong>{p.objet.clone()}</p>
                    <pre class="eve-message" tabindex="0">{p.message.clone()}</pre>
                    <p class="texte-attenue">
                        "Copiez ce message dans votre messagerie, relisez-le, envoyez-le vous-même, puis tracez la relance ci-dessous. \
                         Le message est rédigé avec l'état civil de l'élève (document pour un tiers)."
                    </p>
                }.into_any()
            }
        }}
        <div class="eve-ligne">
            <Selection id="eve-canal".to_string() libelle="Canal utilisé".to_string() valeur=canal options=options_canaux()/>
        </div>
        <ZoneTexte
            id="eve-message".to_string()
            libelle="Message réellement envoyé (facultatif)".to_string()
            valeur=message
            aide="Laissé vide, le message préparé est conservé tel quel.".to_string()
            erreur=Signal::derive(move || erreur.get())
        />
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(tracer)>
            "J'ai relancé : tracer la relance"
        </Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn Historique(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let relances = LocalResource::new(move || {
        version.track();
        async move { session::client().eva16_relances(id).await }
    });
    view! {
        <h3>"Relances tracées"</h3>
        {move || match relances.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des relances…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| relances.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune relance tracée."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau eve-tableau">
                    <caption class="ui-sr">"Relances de l'organisme déjà tracées"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Le"</th>
                            <th scope="col">"Canal"</th>
                            <th scope="col">"Pour l'échéance du"</th>
                            <th scope="col">"Message"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|r| view! {
                            <tr>
                                <th scope="row">{date_heure_paris(r.le)}</th>
                                <td>{libelle_canal(&r.canal)}</td>
                                <td>{date_longue(r.echeance)}</td>
                                <td class="eve-cellule-message">{r.message}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}

#[component]
fn Modifier(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let journal_v = RwSignal::new(0u32);
    let journal = LocalResource::new(move || {
        journal_v.track();
        async move { session::client().eva16_journal(id).await }
    });
    let au = RwSignal::new(String::new());
    let rouvrir = RwSignal::new(false);
    let libelle = RwSignal::new(String::new());
    let referent = RwSignal::new(String::new());
    let effacer = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        journal_v.update(|v| *v += 1);
    }));
    let envoyer = move |_| match corps_modification(
        &au.get_untracked(),
        rouvrir.get_untracked(),
        &libelle.get_untracked(),
        &referent.get_untracked(),
        effacer.get_untracked(),
        &motif.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(corps) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().eva16_modifier(id, &corps).await?;
                Ok("Enseignement externe mis à jour.".to_string())
            });
        }
    };
    view! {
        <h3>"Faire évoluer l'enseignement (direction)"</h3>
        <p class="texte-attenue">
            "Clôture, organisme ou référent. Les autres champs ne changent pas ; chaque changement est journalisé avec son motif."
        </p>
        <div class="eve-ligne">
            <ChampTexte id="eve-au".to_string() libelle="Clore au (facultatif)".to_string() valeur=au genre="date"/>
            <ChampTexte id="eve-libelle".to_string() libelle="Nom de l'organisme (facultatif)".to_string() valeur=libelle/>
            <ChampTexte id="eve-referent".to_string() libelle="Référent (facultatif)".to_string() valeur=referent/>
        </div>
        <Case id="eve-rouvrir".to_string() libelle="Rouvrir l'enseignement clos".to_string() coche=rouvrir/>
        <Case id="eve-effacer".to_string() libelle="Effacer le référent".to_string() coche=effacer/>
        <ZoneTexte
            id="eve-motif".to_string()
            libelle="Motif du changement".to_string()
            valeur=motif
            requis=true
            erreur=Signal::derive(move || erreur.get())
        />
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
            "Enregistrer le changement"
        </Bouton>
        <RetourEcriture ecriture=ecriture/>
        <h3>"Journal des changements"</h3>
        {move || match journal.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun changement depuis la déclaration."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="eve-journal">
                    {l.into_iter().map(|j| {
                        let mut changements: Vec<String> = Vec::new();
                        if j.au_avant != j.au_apres {
                            changements.push(match (j.au_avant, j.au_apres) {
                                (_, Some(a)) => format!("clôture au {}", date_longue(a)),
                                (_, None) => "enseignement rouvert".to_string(),
                            });
                        }
                        if j.organisme_libelle_avant != j.organisme_libelle_apres {
                            changements.push(format!(
                                "organisme : {} → {}",
                                j.organisme_libelle_avant.as_deref().unwrap_or("—"),
                                j.organisme_libelle_apres.as_deref().unwrap_or("—")
                            ));
                        }
                        if j.referent_avant != j.referent_apres {
                            changements.push(format!(
                                "référent : {} → {}",
                                j.referent_avant.as_deref().unwrap_or("—"),
                                j.referent_apres.as_deref().unwrap_or("—")
                            ));
                        }
                        view! {
                            <li>
                                <strong>{date_heure_paris(j.le)}</strong>
                                {format!(" — {} — motif : {}", changements.join(" ; "), j.motif)}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Contrôle du baccalauréat ═══════════════════════════════════

#[component]
pub fn PageControleBac() -> impl IntoView {
    let rendu = Callback::new(|(classe, periode): (Uuid, Uuid)| {
        view! { <ZoneBac classe=classe periode=periode/> }.into_any()
    });
    view! {
        <Title text="Contrôle du baccalauréat"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Contrôle du baccalauréat".to_string()
            sous_titre="En première et en terminale, repérer les enseignements sans moyenne annuelle avant la fin de l'année.".to_string()
        />
        <p class="texte-attenue">
            "Ce contrôle ne bloque rien. Le remède est l'évaluation de remplacement, à proposer à l'élève."
        </p>
        <ChoixClassePeriode
            prefixe="evb"
            message_vide="Le contrôle se fait pour une classe de première ou de terminale et sa dernière période."
            rendu=rendu
        />
    }
}

#[component]
fn ZoneBac(classe: Uuid, periode: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let client = session::client();
        let controle = client.eva16_controle_bac(classe, periode).await?;
        // Les noms viennent de la classe ; un refus ou un échec laisse « Élève non listé » plutôt qu'un identifiant.
        let noms: HashMap<Uuid, String> = client
            .classe(classe, aujourdhui())
            .await
            .map(|d| {
                d.eleves
                    .into_iter()
                    .map(|e| (e.id, format!("{} {}", e.prenom, e.nom)))
                    .collect()
            })
            .unwrap_or_default();
        Ok::<_, ApiError>((controle, noms))
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Contrôle en cours…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((c, noms))) => view! { <ResultatBac c=c noms=noms/> }.into_any(),
        }}
    }
}

#[component]
fn ResultatBac(c: ControleBacDto, noms: HashMap<Uuid, String>) -> impl IntoView {
    let phrase = phrase_bac(&c);
    let niveau = libelle_niveau_bac(&c.niveau);
    let ton = if !c.applicable {
        TonEtat::Neutre
    } else if c.manques.is_empty() {
        TonEtat::Ok
    } else if c.sans_remplacement > 0 {
        TonEtat::Mal
    } else {
        TonEtat::Avertissement
    };
    let groupes = manques_par_eleve(&c, &noms);
    let applicable = c.applicable;
    view! {
        <section class="classe-section" aria-labelledby="evb-resultat">
            <h2 id="evb-resultat">"Résultat du contrôle"</h2>
            <p><Badge libelle=niveau.to_string() ton=ton/>" "{phrase}</p>
            {(applicable && !groupes.is_empty()).then(|| view! {
                <table class="ui-tableau eve-tableau">
                    <caption class="ui-sr">"Enseignements sans moyenne annuelle, élève par élève"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Élève"</th>
                            <th scope="col">"Enseignement"</th>
                            <th scope="col">"Nature"</th>
                            <th scope="col">"Évaluation de remplacement"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {groupes.into_iter().flat_map(|(nom, lignes)| {
                            lignes.into_iter().map(move |m| {
                                let nature = match (m.facultatif, m.externe) {
                                    (true, true) => "Option facultative, suivie hors de l'établissement",
                                    (true, false) => "Option facultative (ne compte pas sans moyenne)",
                                    (false, true) => "Suivi hors de l'établissement : relancer l'organisme",
                                    (false, false) => "Enseignement de l'établissement",
                                };
                                let remplacement = if m.facultatif {
                                    "Sans objet".to_string()
                                } else {
                                    libelle_remplacement(&m.remplacement).to_string()
                                };
                                view! {
                                    <tr>
                                        <th scope="row">{nom.clone()}</th>
                                        <td>{m.matiere}</td>
                                        <td>{nature}</td>
                                        <td>{remplacement}</td>
                                    </tr>
                                }
                            }).collect::<Vec<_>>()
                        }).collect_view()}
                    </tbody>
                </table>
            })}
            {(applicable && c.sans_remplacement > 0).then(|| view! {
                <Alerte
                    niveau=Niveau::Avertissement
                    titre="Des enseignements n'ont aucune évaluation de remplacement convoquée : à proposer aux élèves concernés.".to_string()
                />
            })}
        </section>
    }
}
