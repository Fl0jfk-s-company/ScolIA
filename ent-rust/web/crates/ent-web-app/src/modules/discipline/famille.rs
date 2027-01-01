//! Procédure disciplinaire vue par la famille et l'élève (socle 13, lot D3d).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Procédures de mon enfant / de moi | `/web/discipline/famille` | responsable légal, élève |
//!
//! Règles d'écran : l'écran dit en mots simples où en est la procédure, ce qui est reproché (si le serveur le montre :
//! jamais au parent seulement informé), les délais, les pièces adressées avec « vos droits » écrits par le serveur,
//! et permet de déposer ses observations ou de demander à être reçu. L'ouverture des pièces exige une confirmation
//! par clé d'accès : le serveur la demande et l'écran montre son refus tel quel. Rien n'est jugé côté écran.

use ent_types::discipline_d3::{PieceFamilleDto, ProcedureFamilleDto};
use ent_web_api::discipline_quotidien::PunitionFamilleDto;
use ent_web_api::{ApiError, Enfant};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::harcelement::{SituationsFamille, SIGNALER_HARCELEMENT};
use super::modele_d3::{
    corps_observations, libelle_etat_famille, libelle_etat_remise, options, DEPOTS_FAMILLE,
};
use super::quotidien::libelle_issue;
use super::suivis::SuivisFamille;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PageProcedureFamille() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Procédure disciplinaire"/>
        <EnTetePage
            titre="Procédure disciplinaire".to_string()
            sous_titre="Où en est la procédure, ce qui vous est adressé et ce que vous pouvez faire.".to_string()
        />
        <p>
            <LienBouton href=SIGNALER_HARCELEMENT.to_string() variante=Variante::Secondaire>"Signaler une situation de harcèlement"</LienBouton>
            <LienBouton href="/web/discipline/mon-effacement".to_string() variante=Variante::Secondaire>"Effacement et contestation"</LienBouton>
        </p>
        <super::conseil_suites::MesSeancesConseil/>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => {
                let d = droits.get();
                if d.portail_famille {
                    view! { <VueFamille/> }.into_any()
                } else if d.mes_absences {
                    match moi.eleve_id {
                        Some(id) => view! {
                            <MesPunitions eleve_id=id/>
                            <SuivisFamille eleve_id=id/>
                            <ProceduresEleve eleve_id=id/>
                        }.into_any(),
                        None => view! {
                            <EtatVide titre="Compte non lié à une fiche élève" message="Contactez le secrétariat."/>
                        }.into_any(),
                    }
                } else {
                    view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn VueFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_discipline().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché" message="Aucun enfant n'est lié à votre compte. Contactez le secrétariat."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                {l.into_iter().map(|e: Enfant| {
                    let titre = format!("{} {}", e.prenom.trim(), e.nom.trim());
                    let etiquette = titre.clone();
                    view! {
                        <section class="dis-enfant" aria-label=etiquette>
                            <h2 class="dis-titre-section">{titre}</h2>
                            <PunitionsFamille eleve_id=e.id/>
                            <ProceduresEleve eleve_id=e.id/>
                            <SuivisFamille eleve_id=e.id/>
                            <SituationsFamille eleve_id=e.id/>
                        </section>
                    }
                }).collect_view()}
            }.into_any(),
        }}
    }
}

/// Punitions de l'enfant, vues par son responsable légal, qui peut les contester dans le délai.
#[component]
fn PunitionsFamille(eleve_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .discipline_punitions_famille(eleve_id)
                .await
        }
    });
    view! {
        <h3>"Punitions"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des punitions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune punition" message="Aucune punition n'est enregistrée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|p| view! { <CartePunition p=p version=version/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Punitions et retenues de l'élève connecté, si l'établissement a coché `discipline.eleve_voit_punitions`. Réglage éteint : le
/// serveur refuse et la section ne s'affiche pas. Jamais de contestation ici (réservée au représentant légal, jugée par le serveur).
#[component]
fn MesPunitions(eleve_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || async move {
        session::client()
            .discipline_punitions_famille(eleve_id)
            .await
    });
    view! {
        {move || match liste.get() {
            None | Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! {
                <h2 class="dis-titre-section">"Mes punitions et retenues"</h2>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <h2 class="dis-titre-section">"Mes punitions et retenues"</h2>
                <EtatVide titre="Aucune punition" message="Aucune punition ni retenue n'est enregistrée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <h2 class="dis-titre-section">"Mes punitions et retenues"</h2>
                <ul class="dis-personnes">
                    {l.into_iter().map(|p| view! { <CartePunition p=p version=version/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn CartePunition(p: PunitionFamilleDto, version: RwSignal<u32>) -> impl IntoView {
    let id = p.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let contester = move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture
                .erreur
                .set(Some("Expliquez pourquoi vous contestez.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .discipline_contester_punition(id, &t)
                .await
                .map(|_| "Votre contestation est transmise.".to_string())
        });
    };
    view! {
        <li class="dis-personne" aria-label=format!("Punition {}", p.numero)>
            <strong>{format!("{} · {}", p.type_libelle, date_heure_paris(p.donnee_le))}</strong>
            <p>{p.motif.clone()}</p>
            {p.travail.clone().map(|t| view! { <p>{format!("Travail demandé : {t}")}</p> })}
            {p.retenue_debut.map(|d| view! {
                <p>{format!("Retenue : {}{}", date_heure_paris(d),
                    p.retenue_lieu.clone().map(|l| format!(", {l}")).unwrap_or_default())}</p>
            })}
            <Badge libelle=p.etat_libelle.clone() ton=TonEtat::Info/>
            <RetourEcriture ecriture=ecriture/>
            {p.contestation_en_cours.then(|| view! { <p class="texte-attenue">"Votre contestation est à l'étude."</p> })}
            {p.contestation_reponse.clone().map(|r| view! {
                <p>{format!(
                    "Réponse à votre contestation ({}) : {r}",
                    libelle_issue(p.contestation_issue.as_deref().unwrap_or_default()),
                )}</p>
            })}
            {p.contestable.then(|| view! {
                <Show when=move || ouvert.get() fallback=move || view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Contester"</Bouton>
                }>
                    <ZoneTexte id=format!("pun-cont-{id}") libelle="Votre contestation" valeur=texte requis=true/>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(contester)>"Envoyer la contestation"</Bouton>
                </Show>
            })}
        </li>
    }
}

#[component]
fn ProceduresEleve(eleve_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .discipline_procedures_famille(eleve_id)
                .await
        }
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des procédures…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune procédure" message="Aucune procédure disciplinaire ne vous concerne."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                {l.into_iter().map(|p| view! { <CarteProcedure p=p version=version/> }).collect_view()}
            }.into_any(),
        }}
    }
}

fn jour(d: Option<chrono::NaiveDate>) -> String {
    d.map(date_longue).unwrap_or_else(|| "—".to_string())
}

#[component]
fn CarteProcedure(p: ProcedureFamilleDto, version: RwSignal<u32>) -> impl IntoView {
    let id = p.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(false);
    let nature = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let confirmer = move |_| match corps_observations(&nature.get(), &texte.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_deposer_observations(id, &corps)
                    .await
                    .map(|_| "Votre message est transmis.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let ouvrir = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_ouvrir_pieces(id)
                .await
                .map(|_| "Vos pièces sont ouvertes.".to_string())
        });
    };
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(options(DEPOTS_FAMILLE))
        .collect();
    let a_pieces = !p.pieces.is_empty();
    let pieces = p.pieces.clone();
    let observations = p.mes_observations.clone();
    let sanction = p.sanction.clone();
    view! {
        <article class="dis-personne" aria-label=format!("Procédure {}", p.numero)>
            <h3>{format!("Procédure {}", p.numero)}</h3>
            <p><Badge libelle=libelle_etat_famille(&p.etat) ton=TonEtat::Info/></p>
            {p.faits_reproches.clone().map(|f| view! {
                <p><strong>"Ce qui est reproché : "</strong>{f}</p>
            })}
            <dl class="dis-definitions">
                <dt>"Information notifiée le"</dt><dd>{p.notification_effective_le.map(date_heure_paris).unwrap_or_else(|| "—".to_string())}</dd>
                <dt>"Vous pouvez présenter votre défense jusqu'au"</dt><dd>{jour(p.fin_delai_defense)}</dd>
                <dt>"Une décision peut être prise à partir du"</dt><dd>{jour(p.decision_possible_le)}</dd>
            </dl>
            {sanction.map(|s| view! {
                <Alerte niveau=Niveau::Info titre=format!("Décision du {} : {}", date_longue(s.decision_le), s.libelle)>
                    <p>{format!("Recours possible jusqu'au {}", jour(s.recours_jusqu_au))}</p>
                </Alerte>
            })}
            <RetourEcriture ecriture=ecriture/>
            {a_pieces.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir)>"Ouvrir mes pièces"</Bouton>
                </div>
                <p class="texte-attenue">"L'ouverture est confirmée par votre clé d'accès (passkey) : c'est elle qui date la remise."</p>
            })}
            <ul class="dis-personnes">
                {pieces.into_iter().map(|x| view! { <LignePiece x=x/> }).collect_view()}
            </ul>
            {(!observations.is_empty()).then(|| view! {
                <h4>"Ce que vous avez déposé"</h4>
                <ul>
                    {observations.iter().map(|o| view! {
                        <li>{format!("{} — {}", date_heure_paris(o.cree_le), o.texte.clone().unwrap_or_default())}</li>
                    }).collect_view()}
                </ul>
            })}
            {p.peut_deposer.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Présenter mes observations"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Présenter mes observations".to_string() id=format!("fam-dialogue-{id}")>
                <p>"Vous pouvez écrire vos observations ou demander à être reçu(e). Votre message est versé au dossier."</p>
                <Selection id=format!("fam-nature-{id}") libelle="Ce que vous déposez".to_string() valeur=nature options=choix requis=true/>
                <ZoneTexte id=format!("fam-texte-{id}") libelle="Votre message".to_string() valeur=texte requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Envoyer"</Bouton>
                </div>
            </Dialogue>
        </article>
    }
}

#[component]
fn LignePiece(x: PieceFamilleDto) -> impl IntoView {
    view! {
        <li class="dis-personne">
            <p><strong>{x.titre.clone()}</strong>" "<Badge libelle=libelle_etat_remise(&x.etat) ton=TonEtat::Neutre/></p>
            <p class="texte-attenue">{format!("Émise le {}", date_heure_paris(x.emise_le))}</p>
            {(!x.contenu.is_empty()).then(|| view! { <p class="dis-recit">{x.contenu.clone()}</p> })}
            <p class="texte-attenue">{x.vos_droits.clone()}</p>
        </li>
    }
}
