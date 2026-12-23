//! Discipline, lot D9 : harcèlement (socle 13).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Signaler une situation, mes signalements | `/web/discipline/signaler` | tout compte |
//! | Signalements reçus, situations, ouverture d'une situation | `/web/discipline/harcelement` | référents, direction |
//! | Une situation : personnes, référents, étapes, famille, protection, éloignements, suites, transmissions, clôture | `/web/discipline/harcelement/:id` | référents désignés |
//!
//! Règles d'écran : l'anonymat du signalant, l'accès restreint aux situations sensibles, l'accord de l'élève cible
//! avant une mesure qui le contraint, la portée numérique d'un éloignement (appliquée sans explication à l'auteur) et
//! les refus sont décidés par le serveur, que l'écran montre tels quels. ScolIA ne transmet rien à une autorité : il
//! garde la trace de ce que la direction a fait.

use ent_types::discipline_d9::{
    AutreSituationDto, EloignementDto, EtapeDto, ProtectionDto, SignalementDto, SituationDetailDto,
    SituationDto, SituationFamilleDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton,
    Niveau, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele_d3::options;
use super::modele_d9::{
    corps_cloture, corps_eloignement, corps_faire_etape, corps_faits_etablis, corps_prevoir_etape,
    corps_protection, corps_signalement, corps_situation, corps_suite, corps_transmission,
    date_fin, etapes_restantes, geste_dedie, jours_avant, libelle_cadre, libelle_destinataire,
    libelle_etape, libelle_etat_signalement, libelle_etat_situation, libelle_issue, libelle_lien,
    libelle_nature, libelle_portee, libelle_protection, libelle_role, libelle_source, motif_requis,
    nom_personne, objet_suite, personnes_du_role, peut_ajouter_referent, peut_retirer_referent,
    portee_numerique, protection_contraint_la_cible, ton_etat_situation, SaisieProtection,
    SaisieSituation, AUTRE, CADRES, DESTINATAIRES, ISSUES, LIENS, NATURES_SITUATION, PORTEES,
    PROTECTIONS, ROLES, SOURCES,
};
use super::suivis::RACINE_SUIVIS;
use super::{est_direction, moi_id};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

pub const RACINE_HARCELEMENT: &str = "/web/discipline/harcelement";
pub const SIGNALER_HARCELEMENT: &str = "/web/discipline/signaler";

fn lien_situation(id: Uuid) -> String {
    format!("{RACINE_HARCELEMENT}/{id}")
}

fn avec_choisir(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(options(liste));
    v
}

fn aujourdhui_texte() -> String {
    aujourdhui().format("%Y-%m-%d").to_string()
}

fn ton(code: &str) -> TonEtat {
    match ton_etat_situation(code) {
        "avertissement" => TonEtat::Avertissement,
        "info" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

// ═══════════════════════════ Signaler (tout compte) ═══════════════════════════

#[component]
pub fn PageSignaler() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let droits = use_droits();
    view! {
        <Title text="Signaler une situation de harcèlement"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Signaler une situation".to_string()
            sous_titre="Harcèlement, violence, menace : n'importe qui peut le dire, élève, famille ou personnel.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || droits.get().personnel.then(|| view! {
            <p class="dis-actions">
                <LienBouton href=RACINE_HARCELEMENT.to_string() variante=Variante::Secondaire>"Les situations dont je suis référent"</LienBouton>
                <LienBouton href=RACINE_SUIVIS.to_string() variante=Variante::Secondaire>"Les suivis dont je fais partie"</LienBouton>
            </p>
        })}
        <Alerte niveau=Niveau::Info titre="En cas de danger immédiat".to_string()>
            <p>"Prévenez tout de suite un adulte de l'établissement. Le 3018 répond aux élèves, aux familles et aux professionnels."</p>
        </Alerte>
        <FormulaireSignalement ecriture=ecriture/>
        <MesSignalements version=version/>
    }
}

/// Formulaire de recueil, réutilisé dans la page de la famille.
#[component]
pub fn FormulaireSignalement(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new(String::new());
    let cadre = RwSignal::new(String::new());
    let recit = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)));
    // Un parent désigne un de ses enfants ; la recherche d'élève est réservée au personnel.
    let enfant = RwSignal::new(String::new());
    let droits = use_droits();
    let anonyme = RwSignal::new(false);
    let temoin = RwSignal::new(false);
    let accuse = RwSignal::new(None::<String>);
    let envoyer = move |_| match corps_signalement(
        &nature.get_untracked(),
        &cadre.get_untracked(),
        &recit.get_untracked(),
        eleve
            .get_untracked()
            .map(|(u, _)| u)
            .or_else(|| Uuid::parse_str(&enfant.get_untracked()).ok()),
        anonyme.get_untracked(),
        temoin.get_untracked(),
    ) {
        Ok(corps) => {
            ecriture.lancer(async move {
                let a = session::client().discipline_signaler(&corps).await?;
                let _ = accuse.try_set(Some(format!("{} — {}", a.numero, a.texte)));
                let _ = recit.try_set(String::new());
                Ok(format!("Signalement {} reçu.", a.numero))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="hs-signaler">
            <h2 id="hs-signaler" class="vs-section-titre">"Dire ce qui se passe"</h2>
            <Selection id="hs-nature" libelle="De quoi s'agit-il ?" valeur=nature options=avec_choisir(NATURES_SITUATION) requis=true/>
            <Selection id="hs-cadre" libelle="Où cela se passe-t-il ?" valeur=cadre options=avec_choisir(CADRES) requis=true/>
            <ZoneTexte id="hs-recit" libelle="Racontez ce qui s'est passé" valeur=recit requis=true aide="Qui, quoi, quand, depuis quand. Écrivez avec vos mots."/>
            {move || {
                let d = droits.get();
                if d.personnel {
                    view! {
                        <p class="texte-attenue">"Si vous connaissez l'élève qui subit les faits, vous pouvez le chercher. Sinon, laissez vide."</p>
                        <RechercheEleve id="hs-eleve-q" libelle="Élève concerné (facultatif)" action="Désigner" on_choisir=choisir/>
                        {move || eleve.get().map(|(_, nom)| view! { <p>"Élève concerné : "<strong>{nom}</strong></p> })}
                    }.into_any()
                } else if d.portail_famille {
                    view! { <ChoixEnfantConcerne valeur=enfant/> }.into_any()
                } else {
                    ().into_any()
                }
            }}
            <Case id="hs-temoin" libelle="J'ai été témoin des faits" coche=temoin/>
            <Case id="hs-anonyme" libelle="Je ne veux pas que mon nom soit montré à l'équipe qui traite le signalement" coche=anonyme/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer le signalement"</Bouton>
            </div>
            {move || accuse.get().map(|t| view! { <Alerte niveau=Niveau::Info titre="Signalement reçu".to_string()><p>{t}</p></Alerte> })}
        </section>
    }
}

#[component]
fn ChoixEnfantConcerne(valeur: RwSignal<String>) -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_discipline().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Je ne le précise pas".to_string())];
                options.extend(l.into_iter().map(|e| (e.id.to_string(), format!("{} {}", e.prenom.trim(), e.nom.trim()))));
                view! { <Selection id="hs-enfant" libelle="Votre enfant concerné (facultatif)" valeur=valeur options=options/> }.into_any()
            }
        }}
    }
}

#[component]
fn MesSignalements(version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_mes_signalements().await }
    });
    view! {
        <section class="ra-section" aria-labelledby="hs-miens">
            <h2 id="hs-miens" class="vs-section-titre">"Mes signalements"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos signalements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Vous n'avez fait aucun signalement."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|m| view! {
                            <li class="dis-personne">
                                <strong>{m.numero.clone()}</strong>" · "{libelle_nature(&m.nature)}" · reçu le "{date_heure_paris(m.recu_le)}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ═══════════════════════════ Harcèlement : vue des référents ═══════════════════════════

#[component]
pub fn PageHarcelement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let depart = RwSignal::new(None::<SignalementDto>);
    // La file des signalements et l'ouverture sont à qui gère ; un référent ne voit que ses situations.
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("discipline.harcelement.gerer"));
    view! {
        <Title text="Harcèlement"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Harcèlement".to_string()
            sous_titre="Signalements reçus et situations en cours : protéger l'élève cible d'abord.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><LienBouton href=SIGNALER_HARCELEMENT.to_string() variante=Variante::Secondaire>"Faire un signalement"</LienBouton></p>
        {move || gere.get().then(|| view! { <Signalements version=version ecriture=ecriture depart=depart/> })}
        <Situations version=version/>
        {move || gere.get().then(|| view! { <OuvrirSituation ecriture=ecriture depart=depart/> })}
    }
}

#[component]
fn Signalements(
    version: RwSignal<u32>,
    ecriture: Ecriture,
    depart: RwSignal<Option<SignalementDto>>,
) -> impl IntoView {
    let tous = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let t = tous.get();
        async move { session::client().discipline_signalements(t).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="hs-recus">
            <h2 id="hs-recus" class="vs-section-titre">"Signalements reçus"</h2>
            <Case id="hs-tous" libelle="Montrer aussi les signalements déjà traités" coche=tous/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des signalements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun signalement".to_string()>"Aucun signalement à traiter."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <CarteSignalement s=s ecriture=ecriture depart=depart/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CarteSignalement(
    s: SignalementDto,
    ecriture: Ecriture,
    depart: RwSignal<Option<SignalementDto>>,
) -> impl IntoView {
    let id = s.id;
    let recu = s.etat == "recu";
    let motif = RwSignal::new(String::new());
    let pour_ouvrir = s.clone();
    let confirmation = RwSignal::new(false);
    let non_fonde = move |confirme: bool| match motif_requis(&motif.get_untracked()) {
        Ok(m) if confirme => ecriture.lancer(async move {
            session::client()
                .discipline_signalement_non_fonde(id, &m)
                .await
                .map(|_| "Signalement classé non fondé.".to_string())
        }),
        Ok(_) => confirmation.set(true),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{s.numero.clone()}</strong>" · "{libelle_nature(&s.nature)}" · "{libelle_cadre(&s.cadre)}" "
                <Badge libelle=libelle_etat_signalement(&s.etat) ton=if recu { TonEtat::Avertissement } else { TonEtat::Neutre }/>
            </p>
            <p>{s.recit.clone()}</p>
            <p class="texte-attenue">
                {format!("Reçu le {} · ", date_heure_paris(s.recu_le))}
                {match (s.anonyme, s.signalant_nom.clone()) {
                    (true, _) => "signalant anonyme".to_string(),
                    (false, Some(n)) => format!("signalé par {n}"),
                    (false, None) => "signalant non indiqué".to_string(),
                }}
                {s.eleve_id.map(|e| view! { " · élève concerné : "<NomEleve eleve=e/> })}
            </p>
            {s.situation_id.map(|sid| view! { <LienBouton href=lien_situation(sid) variante=Variante::Secondaire>"Ouvrir la situation"</LienBouton> })}
            {recu.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| depart.set(Some(pour_ouvrir.clone())))>"Ouvrir une situation à partir de ce signalement"</Bouton>
                </div>
                <ZoneTexte id=format!("hs-nf-{id}") libelle="Motif (pour classer non fondé)" valeur=motif/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| non_fonde(false))>"Classer non fondé"</Bouton>
                </div>
                <Confirmation ouvert=confirmation id=format!("hs-nf-conf-{id}") titre="Classer non fondé ?".to_string()
                    message="Le signalement ne donnera lieu à aucune situation.".to_string()
                    libelle_confirmer="Classer" libelle_annuler="Retour" danger=true
                    on_confirmer=Callback::new(move |_| non_fonde(true))/>
            })}
        </li>
    }
}

#[component]
fn Situations(version: RwSignal<u32>) -> impl IntoView {
    let closes = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let c = closes.get();
        async move { session::client().discipline_situations(c).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="hs-situations">
            <h2 id="hs-situations" class="vs-section-titre">"Situations"</h2>
            <Case id="hs-closes" libelle="Montrer aussi les situations closes" coche=closes/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des situations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune situation".to_string()>"Aucune situation de harcèlement à afficher."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <LigneSituation s=s/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneSituation(s: SituationDto) -> impl IntoView {
    let auj = aujourdhui();
    let point_du = s.point_suivi_le.filter(|_| s.point_suivi_fait_le.is_none());
    view! {
        <li class="dis-personne">
            <p>
                <strong>{s.numero.clone()}</strong>" · "{libelle_nature(&s.nature)}" "
                <Badge libelle=libelle_etat_situation(&s.etat) ton=ton(&s.etat)/>
                {s.sensible.then(|| view! { " "<Badge libelle="Sensible" ton=TonEtat::Avertissement/> })}
            </p>
            <p class="texte-attenue">
                {format!("Ouverte le {}", date_heure_paris(s.cree_le))}
                {s.faits_etablis_le.map(|d| format!(" · faits établis le {}", date_longue(d)))}
                {point_du.map(|d| if jours_avant(d, auj) < 0 { " · point de suivi en retard".to_string() } else { format!(" · point de suivi le {}", date_longue(d)) })}
            </p>
            <LienBouton href=lien_situation(s.id) variante=Variante::Secondaire>"Ouvrir la situation"</LienBouton>
        </li>
    }
}

#[component]
fn OuvrirSituation(ecriture: Ecriture, depart: RwSignal<Option<SignalementDto>>) -> impl IntoView {
    let source = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let phare = RwSignal::new(true);
    let referents = RwSignal::new(Vec::<(Uuid, String)>::new());
    let personnes = RwSignal::new(Vec::<(Uuid, String, String)>::new());
    let role = RwSignal::new("cible".to_string());
    // Chaque changement de signalement repart d'un formulaire vide, puis préremplit source, nature et élève.
    // Un nom vide est affiché à partir de l'identifiant de l'élève.
    Effect::new(move |_| {
        let s = depart.get();
        source.set(s.as_ref().map(|s| s.source.clone()).unwrap_or_default());
        nature.set(s.as_ref().map(|s| s.nature.clone()).unwrap_or_default());
        phare.set(true);
        referents.set(Vec::new());
        role.set("cible".to_string());
        personnes.set(
            s.and_then(|s| s.eleve_id)
                .map(|e| vec![(e, String::new(), "cible".to_string())])
                .unwrap_or_default(),
        );
    });
    let ajouter_referent = Callback::new(move |c: (Uuid, String)| {
        referents.update(|r| {
            if !r.iter().any(|(u, _)| *u == c.0) {
                r.push(c);
            }
        })
    });
    let ajouter_personne = Callback::new(move |c: (Uuid, String)| {
        let r = role.get_untracked();
        personnes.update(|p| {
            if !p.iter().any(|(u, _, rr)| *u == c.0 && *rr == r) {
                p.push((c.0, c.1, r));
            }
        })
    });
    let ouvrir = move |_| {
        let saisie = SaisieSituation {
            signalement: depart.get_untracked().map(|s| s.id),
            source: source.get_untracked(),
            nature: nature.get_untracked(),
            protocole_phare: phare.get_untracked(),
            referents: referents.get_untracked().iter().map(|(u, _)| *u).collect(),
            personnes: personnes
                .get_untracked()
                .iter()
                .map(|(u, _, r)| (*u, r.clone()))
                .collect(),
        };
        match corps_situation(&saisie) {
            Ok(corps) => ecriture.lancer(async move {
                let d = session::client()
                    .discipline_ouvrir_situation(&corps)
                    .await?;
                let _ = depart.try_set(None);
                Ok(format!("Situation {} ouverte.", d.situation.numero))
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section class="ra-section" aria-labelledby="hs-ouvrir">
            <h2 id="hs-ouvrir" class="vs-section-titre">"Ouvrir une situation"</h2>
            {move || depart.get().map(|s| view! {
                <Alerte niveau=Niveau::Info titre=format!("À partir du signalement {}", s.numero)>
                    <p>{s.recit.clone()}</p>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| depart.set(None))>"Ne pas rattacher à ce signalement"</Bouton>
                    </div>
                </Alerte>
            })}
            <Selection id="hs-o-source" libelle="D'où vient l'information" valeur=source options=avec_choisir(SOURCES) requis=true/>
            <Selection id="hs-o-nature" libelle="Nature" valeur=nature options=avec_choisir(NATURES_SITUATION) requis=true/>
            <Case id="hs-o-phare" libelle="Suivre le protocole pHARe" coche=phare/>
            <RecherchePersonnel id="hs-o-ref-q" libelle="Rechercher un référent de la situation" action="Désigner le référent" on_choisir=ajouter_referent/>
            {move || {
                let r = referents.get();
                (!r.is_empty()).then(|| view! { <p>"Référents : "{r.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>().join(", ")}</p> })
            }}
            <Selection id="hs-o-role" libelle="Rôle de l'élève à ajouter" valeur=role options=options(ROLES)/>
            <RechercheEleve id="hs-o-el-q" libelle="Rechercher un élève (nom, prénom ou classe)" action="Ajouter" on_choisir=ajouter_personne/>
            {move || {
                let p = personnes.get();
                (!p.is_empty()).then(|| view! {
                    <ul class="dis-personnes">
                        {p.iter().enumerate().map(|(i, (eleve, nom, r))| view! {
                            <li class="dis-personne">
                                {if nom.is_empty() {
                                    view! { <NomEleve eleve=*eleve/> }.into_any()
                                } else {
                                    nom.clone().into_any()
                                }}
                                {format!(" · {}", libelle_role(r))}
                                <div class="dis-actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| personnes.update(|l| { l.remove(i); }))>"Retirer"</Bouton>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                })
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir la situation"</Bouton>
            </div>
        </section>
    }
}

// ═══════════════════════════ Une situation ═══════════════════════════

#[component]
pub fn PageSituation() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|v| Uuid::parse_str(&v).ok())
    };
    view! {
        <Title text="Situation de harcèlement"/>
        {move || match id() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Situation introuvable".to_string()>"Cette adresse n'est pas celle d'une situation."</Alerte> }.into_any(),
            Some(id) => view! { <ContenuSituation id=id/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuSituation(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_situation(id).await }
    });
    // Résultats et lectures vivent ici : un rechargement de la situation ne les efface pas.
    let texte_famille = RwSignal::new(None::<String>);
    let autres = RwSignal::new(None::<(Uuid, Vec<AutreSituationDto>)>);
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <EnTetePage
            surtitre="Discipline · Harcèlement".to_string()
            titre="Situation de harcèlement".to_string()
            sous_titre="Protocole, protection de l'élève cible, famille, suites et clôture.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <RetourEcriture ecriture=lecture/>
        <p><LienBouton href=RACINE_HARCELEMENT.to_string() variante=Variante::Secondaire>"Toutes les situations"</LienBouton></p>
        {move || match detail.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la situation…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <CorpsSituation d=d ecriture=ecriture lecture=lecture texte_famille=texte_famille autres=autres/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsSituation(
    d: SituationDetailDto,
    ecriture: Ecriture,
    lecture: Ecriture,
    texte_famille: RwSignal<Option<String>>,
    autres: RwSignal<Option<(Uuid, Vec<AutreSituationDto>)>>,
) -> impl IntoView {
    let s = d.situation.clone();
    let id = s.id;
    let ouverte = s.etat != "close";
    let faits = RwSignal::new(aujourdhui_texte());
    let poser_faits = move |_| match corps_faits_etablis(&faits.get_untracked()) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_situation_faits_etablis(id, &corps)
                .await
                .map(|_| "Faits établis enregistrés.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let point_fait = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_situation_point_suivi(id)
                .await
                .map(|_| "Point de suivi noté comme fait.".to_string())
        })
    };
    let point_a_faire = s.point_suivi_le.is_some() && s.point_suivi_fait_le.is_none() && !ouverte;
    let personnes = d.personnes.clone();
    view! {
        <section class="ra-section" aria-labelledby="hd-resume">
            <h2 id="hd-resume" class="vs-section-titre">{format!("Situation {}", s.numero)}</h2>
            <p>
                {libelle_nature(&s.nature)}" "
                <Badge libelle=libelle_etat_situation(&s.etat) ton=ton(&s.etat)/>
                {s.sensible.then(|| view! { " "<Badge libelle="Sensible : accès restreint" ton=TonEtat::Avertissement/> })}
                {(s.protocole == "phare").then(|| view! { " "<Badge libelle="Protocole pHARe" ton=TonEtat::Info/> })}
            </p>
            <p class="texte-attenue">
                {format!("Source : {} · ouverte le {}", libelle_source(&s.source), date_heure_paris(s.cree_le))}
                {s.faits_etablis_le.map(|f| format!(" · faits établis le {}", date_longue(f)))}
            </p>
            {s.issue.clone().map(|i| view! {
                <Alerte niveau=Niveau::Info titre=format!("Close : {}", libelle_issue(&i))>
                    <p>{s.bilan.clone().unwrap_or_default()}</p>
                    {s.close_le.map(|c| view! { <p class="texte-attenue">{format!("Close le {}", date_heure_paris(c))}</p> })}
                </Alerte>
            })}
            {point_a_faire.then(|| view! {
                <p>{format!("Point de suivi prévu le {}. ", date_longue(s.point_suivi_le.unwrap()))}</p>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(point_fait)>"Le point de suivi est fait"</Bouton>
                </div>
            })}
            {s.point_suivi_fait_le.map(|f| view! { <p class="texte-attenue">{format!("Point de suivi fait le {}", date_longue(f))}</p> })}
            {(s.faits_etablis_le.is_none() && ouverte).then(|| view! {
                <ChampTexte id="hd-faits" libelle="Faits établis le" valeur=faits genre="date"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(poser_faits)>"Constater que les faits sont établis"</Bouton>
                </div>
            })}
        </section>
        {d.signalement.clone().map(|sig| view! { <SignalementOrigine s=sig/> })}
        <Personnes situation=id personnes=d.personnes.clone() ouverte=ouverte ecriture=ecriture/>
        <Referents situation=id d=d.clone() ouverte=ouverte ecriture=ecriture/>
        <Etapes situation=id etapes=d.etapes.clone() ouverte=ouverte ecriture=ecriture/>
        <Famille situation=id personnes=personnes.clone() non_informee=s.famille_non_informee ouverte=ouverte ecriture=ecriture texte=texte_famille/>
        <Protection situation=id protections=d.protections.clone() personnes=personnes.clone() ouverte=ouverte ecriture=ecriture/>
        <Eloignements situation=id eloignements=d.eloignements.clone() personnes=personnes.clone() ouverte=ouverte ecriture=ecriture/>
        <Suites situation=id d=d.clone() ecriture=ecriture lecture=lecture autres=autres/>
        <Transmissions situation=id d=d.clone() ouverte=ouverte ecriture=ecriture/>
        {ouverte.then(|| view! { <Cloture situation=id ecriture=ecriture/> })}
    }
}

#[component]
fn SignalementOrigine(s: SignalementDto) -> impl IntoView {
    view! {
        <section class="ra-section" aria-labelledby="hd-origine">
            <h2 id="hd-origine" class="vs-section-titre">"Signalement d'origine"</h2>
            <p>
                <strong>{s.numero.clone()}</strong>" · "{libelle_nature(&s.nature)}" · "{libelle_cadre(&s.cadre)}
            </p>
            <p>{s.recit.clone()}</p>
            <p class="texte-attenue">
                {format!("Reçu le {} · ", date_heure_paris(s.recu_le))}
                {if s.anonyme { "signalant anonyme".to_string() } else { s.signalant_nom.clone().map(|n| format!("signalé par {n}")).unwrap_or_default() }}
            </p>
        </section>
    }
}

#[component]
fn Personnes(
    situation: Uuid,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let role = RwSignal::new("cible".to_string());
    let choisir = Callback::new(move |(eleve, _): (Uuid, String)| {
        let r = role.get_untracked();
        ecriture.lancer(async move {
            let corps = ent_types::discipline_d9::PersonneBody {
                eleve_id: eleve,
                role: r,
            };
            session::client()
                .discipline_situation_designer(situation, &corps)
                .await
                .map(|_| "Élève ajouté à la situation.".to_string())
        })
    });
    let groupes: Vec<(&'static str, &'static str)> = ROLES.to_vec();
    view! {
        <section class="ra-section" aria-labelledby="hd-personnes">
            <h2 id="hd-personnes" class="vs-section-titre">"Élèves concernés"</h2>
            {groupes.into_iter().map(|(code, libelle)| {
                let l: Vec<_> = personnes_du_role(&personnes, code).into_iter().cloned().collect();
                (!l.is_empty()).then(|| view! {
                    <h3>{libelle}</h3>
                    <ul class="dis-personnes">
                        {l.into_iter().map(|p| {
                            let pid = p.id;
                            let confirmation = RwSignal::new(false);
                            let retirer = move |_| ecriture.lancer(async move {
                                session::client()
                                    .discipline_situation_retirer_personne(pid)
                                    .await
                                    .map(|_| "Élève retiré de la situation.".to_string())
                            });
                            let message = format!("{} {} ne fera plus partie de la situation.", p.prenom, p.nom);
                            view! {
                                <li class="dis-personne">
                                    <strong>{format!("{} {}", p.prenom, p.nom)}</strong>
                                    {ouverte.then(|| view! {
                                        <div class="dis-actions">
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(true))>"Retirer"</Bouton>
                                        </div>
                                        <Confirmation ouvert=confirmation id=format!("hd-p-ret-{pid}") titre="Retirer l'élève ?".to_string()
                                            message=message.clone() libelle_confirmer="Retirer" libelle_annuler="Retour" danger=true
                                            on_confirmer=Callback::new(retirer)/>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })
            }).collect_view()}
            {ouverte.then(|| view! {
                <h3>"Ajouter un élève"</h3>
                <Selection id="hd-p-role" libelle="Rôle" valeur=role options=options(ROLES)/>
                <RechercheEleve id="hd-p-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Ajouter" on_choisir=choisir/>
            })}
        </section>
    }
}

#[component]
fn Referents(
    situation: Uuid,
    d: SituationDetailDto,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let choisir = Callback::new(move |(user, _): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client()
                .discipline_situation_ajouter_referent(situation, user)
                .await
                .map(|_| "Référent ajouté.".to_string())
        })
    });
    let actifs: Vec<_> = d
        .referents
        .into_iter()
        .filter(|r| r.fin.is_none())
        .collect();
    let sensible = d.situation.sensible;
    let nb = actifs.len();
    let ids: Vec<Uuid> = actifs.iter().map(|r| r.user_id).collect();
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("discipline.harcelement.gerer"));
    let (direction, moi) = (est_direction(), moi_id());
    let ajoute = Memo::new(move |_| peut_ajouter_referent(gere.get(), sensible, direction.get()));
    let retire = Memo::new(move |_| {
        let referent = moi.get().is_some_and(|u| ids.contains(&u));
        peut_retirer_referent(gere.get(), sensible, direction.get(), referent, nb, ouverte)
    });
    view! {
        <section class="ra-section" aria-labelledby="hd-referents">
            <h2 id="hd-referents" class="vs-section-titre">"Référents de la situation"</h2>
            {actifs.is_empty().then(|| view! { <p class="texte-attenue">"Aucun référent."</p> })}
            <ul class="dis-personnes">
                {actifs.into_iter().map(|r| {
                    let user = r.user_id;
                    let retirer = move |_| ecriture.lancer(async move {
                        session::client()
                            .discipline_situation_retirer_referent(situation, user)
                            .await
                            .map(|_| "Référent retiré.".to_string())
                    });
                    view! {
                        <li class="dis-personne">
                            <strong>{r.nom.clone().unwrap_or_else(|| "Référent".to_string())}</strong>
                            {move || (ouverte && retire.get()).then(|| view! {
                                <div class="dis-actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer"</Bouton>
                                </div>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || (ouverte && ajoute.get()).then(|| view! {
                <RecherchePersonnel id="hd-r-q" libelle="Ajouter un référent" action="Désigner le référent" on_choisir=choisir/>
            })}
        </section>
    }
}

#[component]
fn Etapes(
    situation: Uuid,
    etapes: Vec<EtapeDto>,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let deja: Vec<String> = etapes.iter().map(|e| e.etape.clone()).collect();
    let restantes = etapes_restantes(&deja);
    let etape = RwSignal::new(String::new());
    let prevue = RwSignal::new(String::new());
    let prevoir =
        move |_| match corps_prevoir_etape(&etape.get_untracked(), &prevue.get_untracked()) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_situation_prevoir_etape(situation, &corps)
                    .await
                    .map(|_| "Étape prévue.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        };
    let auj = aujourdhui();
    view! {
        <section class="ra-section" aria-labelledby="hd-etapes">
            <h2 id="hd-etapes" class="vs-section-titre">"Protocole : étapes"</h2>
            {etapes.is_empty().then(|| view! { <p class="texte-attenue">"Aucune étape prévue."</p> })}
            <ul class="dis-personnes">
                {etapes.into_iter().map(|e| {
                    let code = e.etape.clone();
                    let note = RwSignal::new(String::new());
                    let faite = e.faite_le.is_some();
                    let faire = move |_| match corps_faire_etape(&code, &note.get_untracked()) {
                        Ok(corps) => ecriture.lancer(async move {
                            session::client()
                                .discipline_situation_faire_etape(situation, &corps)
                                .await
                                .map(|_| "Étape marquée comme faite.".to_string())
                        }),
                        Err(m) => ecriture.erreur.set(Some(m)),
                    };
                    let en_retard = !faite && e.prevue_le.is_some_and(|p| jours_avant(p, auj) < 0);
                    view! {
                        <li class="dis-personne">
                            <p>
                                <strong>{libelle_etape(&e.etape)}</strong>" "
                                {if faite { view! { <Badge libelle="Faite" ton=TonEtat::Ok/> }.into_any() } else if en_retard { view! { <Badge libelle="En retard" ton=TonEtat::Avertissement/> }.into_any() } else { view! { <Badge libelle="À faire" ton=TonEtat::Info/> }.into_any() }}
                            </p>
                            <p class="texte-attenue">
                                {e.prevue_le.map(|d| format!("Prévue le {}", date_longue(d)))}
                                {e.faite_le.map(|d| format!(" · faite le {}", date_longue(d)))}
                            </p>
                            {e.note.clone().map(|n| view! { <p>{n}</p> })}
                            {(ouverte && !faite).then(|| match geste_dedie(&e.etape) {
                                Some(t) => view! { <p class="texte-attenue">{t}</p> }.into_any(),
                                None => view! {
                                    <ZoneTexte id=format!("hd-en-{}", e.id) libelle="Note (facultative)" valeur=note/>
                                    <div class="dis-actions">
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(faire)>"Marquer comme faite"</Bouton>
                                    </div>
                                }.into_any(),
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {(ouverte && !restantes.is_empty()).then(|| view! {
                <h3>"Prévoir une étape"</h3>
                <Selection id="hd-e-etape" libelle="Étape" valeur=etape options={
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(restantes.iter().map(|(c, l)| (c.to_string(), l.to_string())));
                    o
                }/>
                <ChampTexte id="hd-e-date" libelle="Prévue le" valeur=prevue genre="date"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(prevoir)>"Prévoir l'étape"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn Famille(
    situation: Uuid,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    non_informee: bool,
    ouverte: bool,
    ecriture: Ecriture,
    texte: RwSignal<Option<String>>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let confirmation = RwSignal::new(false);
    let cibles: Vec<_> = personnes_du_role(&personnes, "cible")
        .into_iter()
        .cloned()
        .collect();
    let ne_pas_informer = move |confirme: bool| match motif_requis(&motif.get_untracked()) {
        Ok(m) if confirme => ecriture.lancer(async move {
            session::client()
                .discipline_situation_famille_non_informee(situation, &m)
                .await
                .map(|_| "Décision de ne pas informer la famille enregistrée.".to_string())
        }),
        Ok(_) => confirmation.set(true),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let direction = est_direction();
    view! {
        <section class="ra-section" aria-labelledby="hd-famille">
            <h2 id="hd-famille" class="vs-section-titre">"Famille de l'élève cible"</h2>
            {non_informee.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Famille non informée".to_string()><p>"La direction a décidé de ne pas informer la famille ; le motif est conservé."</p></Alerte> })}
            {(cibles.is_empty()).then(|| view! { <p class="texte-attenue">"Aucun élève cible désigné."</p> })}
            {(ouverte && !non_informee).then(|| view! {
                <ul class="dis-personnes">
                    {cibles.into_iter().map(|p| {
                        let eleve = p.eleve_id;
                        let informer = move |_| ecriture.lancer(async move {
                            let i = session::client().discipline_situation_informer_famille(situation, eleve).await?;
                            let _ = texte.try_set(Some(i.texte));
                            Ok("Information de la famille enregistrée.".to_string())
                        });
                        let confirmer_info = RwSignal::new(false);
                        let message = format!("La famille de {} {} recevra l'information sur la situation.", p.prenom, p.nom);
                        view! {
                            <li class="dis-personne">
                                <strong>{format!("{} {}", p.prenom, p.nom)}</strong>
                                <div class="dis-actions">
                                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer_info.set(true))>"Informer la famille"</Bouton>
                                </div>
                                <Confirmation ouvert=confirmer_info id=format!("hd-f-info-{eleve}") titre="Informer la famille ?".to_string()
                                    message=message libelle_confirmer="Informer" libelle_annuler="Retour"
                                    on_confirmer=Callback::new(informer)/>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {move || texte.get().map(|t| view! { <Alerte niveau=Niveau::Info titre="Texte adressé à la famille".to_string()><p>{t}</p></Alerte> })}
                {move || direction.get().then(|| view! {
                    <ZoneTexte id="hd-f-motif" libelle="Motif (pour ne pas informer la famille : décision de la direction)" valeur=motif/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ne_pas_informer(false))>"Ne pas informer la famille"</Bouton>
                    </div>
                    <Confirmation ouvert=confirmation id="hd-f-conf".to_string() titre="Ne pas informer la famille ?".to_string()
                        message="Cette décision est enregistrée avec son motif.".to_string()
                        libelle_confirmer="Ne pas informer" libelle_annuler="Retour" danger=true
                        on_confirmer=Callback::new(move |_| ne_pas_informer(true))/>
                })}
            })}
        </section>
    }
}

#[component]
fn Protection(
    situation: Uuid,
    protections: Vec<ProtectionDto>,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let type_mesure = RwSignal::new(String::new());
    let precision = RwSignal::new(String::new());
    let accord = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui_texte());
    let fin = RwSignal::new(String::new());
    let responsable = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| responsable.set(Some(c)));
    let cibles: Vec<_> = personnes_du_role(&personnes, "cible")
        .into_iter()
        .cloned()
        .collect();
    let mut options_cibles = vec![(String::new(), "Choisir…".to_string())];
    options_cibles.extend(
        cibles
            .iter()
            .map(|p| (p.eleve_id.to_string(), format!("{} {}", p.prenom, p.nom))),
    );
    let poser = move |_| {
        let saisie = SaisieProtection {
            eleve: eleve.get_untracked(),
            type_mesure: type_mesure.get_untracked(),
            precision: precision.get_untracked(),
            accord: accord.get_untracked(),
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
        };
        match corps_protection(
            situation,
            responsable.get_untracked().map(|(u, _)| u),
            &saisie,
        ) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_proteger(&corps)
                    .await
                    .map(|_| "Mesure de protection posée.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section class="ra-section" aria-labelledby="hd-protection">
            <h2 id="hd-protection" class="vs-section-titre">"Protection de l'élève cible"</h2>
            <p class="texte-attenue">"On n'éloigne jamais la cible contre son gré : une mesure qui la contraint exige son accord."</p>
            {protections.is_empty().then(|| view! { <p class="texte-attenue">"Aucune mesure de protection."</p> })}
            <ul class="dis-personnes">
                {protections.into_iter().map(|p| view! { <LigneProtection p=p personnes=personnes.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            {ouverte.then(|| view! {
                <h3>"Poser une mesure de protection"</h3>
                <Selection id="hd-pr-eleve" libelle="Élève protégé" valeur=eleve options=options_cibles requis=true/>
                <Selection id="hd-pr-type" libelle="Mesure" valeur=type_mesure options=avec_choisir(PROTECTIONS) requis=true/>
                <ZoneTexte id="hd-pr-precision" libelle="Précision (facultatif)" valeur=precision/>
                <ChampTexte id="hd-pr-accord" libelle="Accord de l'élève recueilli le (obligatoire si la mesure le contraint)" valeur=accord genre="date"/>
                <ChampTexte id="hd-pr-debut" libelle="Début" valeur=debut genre="date" requis=true/>
                <ChampTexte id="hd-pr-fin" libelle="Fin (facultatif)" valeur=fin genre="date"/>
                <RecherchePersonnel id="hd-pr-resp-q" libelle="Rechercher le responsable de la mesure" action="Désigner le responsable" on_choisir=choisir/>
                {move || responsable.get().map(|(_, nom)| view! { <p>"Responsable : "<strong>{nom}</strong></p> })}
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(poser)>"Poser la mesure"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneProtection(
    p: ProtectionDto,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = p.id;
    let fin = RwSignal::new(aujourdhui_texte());
    // Le serveur ne termine que les mesures sans fin.
    let terminable = p.fin.is_none();
    let terminer = move |_| match date_fin(&fin.get_untracked()) {
        Ok(f) => ecriture.lancer(async move {
            session::client()
                .discipline_terminer_protection(id, f)
                .await
                .map(|_| "Mesure terminée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{libelle_protection(&p.type_mesure)}</strong>" · "{nom_personne(&personnes, p.eleve_id)}
                {protection_contraint_la_cible(&p.type_mesure).then(|| view! { " "<Badge libelle="Accord requis" ton=TonEtat::Info/> })}
            </p>
            {p.precision_texte.clone().map(|t| view! { <p>{t}</p> })}
            <p class="texte-attenue">
                {format!("Du {}", date_longue(p.debut))}
                {p.fin.map(|f| format!(" au {}", date_longue(f)))}
                {p.accord_recueilli_le.map(|a| format!(" · accord recueilli le {}", date_longue(a)))}
            </p>
            {terminable.then(|| view! {
                <ChampTexte id=format!("hd-pr-f-{id}") libelle="Terminer la mesure le" valeur=fin genre="date"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(terminer)>"Terminer la mesure"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn Eloignements(
    situation: Uuid,
    eloignements: Vec<EloignementDto>,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let x = RwSignal::new(String::new());
    let y = RwSignal::new(String::new());
    let portee = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui_texte());
    let fin = RwSignal::new(String::new());
    let mut options_eleves = vec![(String::new(), "Choisir…".to_string())];
    options_eleves.extend(
        personnes
            .iter()
            .filter(|p| p.fin.is_none() && p.role != "temoin")
            .map(|p| {
                (
                    p.eleve_id.to_string(),
                    format!("{} {} ({})", p.prenom, p.nom, libelle_role(&p.role)),
                )
            }),
    );
    let (ox, oy) = (options_eleves.clone(), options_eleves);
    let eloigner = move |_| match corps_eloignement(
        situation,
        &x.get_untracked(),
        &y.get_untracked(),
        &portee.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_eloigner(&corps)
                .await
                .map(|_| "Éloignement posé.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="hd-eloignements">
            <h2 id="hd-eloignements" class="vs-section-titre">"Éloignements"</h2>
            <p class="texte-attenue">"Une portée numérique (messagerie, espaces partagés, partout) est appliquée sans explication donnée à l'auteur."</p>
            {eloignements.is_empty().then(|| view! { <p class="texte-attenue">"Aucun éloignement."</p> })}
            <ul class="dis-personnes">
                {eloignements.into_iter().map(|e| view! { <LigneEloignement e=e personnes=personnes.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            {ouverte.then(|| view! {
                <h3>"Éloigner deux élèves"</h3>
                <Selection id="hd-el-x" libelle="Premier élève" valeur=x options=ox requis=true/>
                <Selection id="hd-el-y" libelle="Second élève" valeur=y options=oy requis=true/>
                <Selection id="hd-el-portee" libelle="Portée" valeur=portee options=avec_choisir(PORTEES) requis=true/>
                {move || portee_numerique(&portee.get()).then(|| view! { <p class="texte-attenue">"Cette portée est appliquée par la messagerie sans explication à l'auteur."</p> })}
                <ChampTexte id="hd-el-debut" libelle="Début" valeur=debut genre="date" requis=true/>
                <ChampTexte id="hd-el-fin" libelle="Fin (facultatif)" valeur=fin genre="date"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(eloigner)>"Poser l'éloignement"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneEloignement(
    e: EloignementDto,
    personnes: Vec<ent_types::discipline_d9::PersonneSituationDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let motif = RwSignal::new(String::new());
    let leve = e.leve_le.is_some();
    let lever = move |_| match motif_requis(&motif.get_untracked()) {
        Ok(m) => ecriture.lancer(async move {
            session::client()
                .discipline_lever_eloignement(id, &m)
                .await
                .map(|_| "Éloignement levé.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{format!("{} et {}", nom_personne(&personnes, e.eleve_a_id), nom_personne(&personnes, e.eleve_b_id))}</strong>
                " · "{libelle_portee(&e.portee)}" "
                {leve.then(|| view! { <Badge libelle="Levé" ton=TonEtat::Neutre/> })}
            </p>
            <p class="texte-attenue">
                {format!("Du {}", date_longue(e.debut))}
                {e.fin.map(|f| format!(" au {}", date_longue(f)))}
                {e.leve_le.map(|l| format!(" · levé le {}", date_heure_paris(l)))}
            </p>
            {(!leve).then(|| view! {
                <ZoneTexte id=format!("hd-el-m-{id}") libelle="Motif (pour lever l'éloignement)" valeur=motif/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(lever)>"Lever l'éloignement"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn Suites(
    situation: Uuid,
    d: SituationDetailDto,
    ecriture: Ecriture,
    lecture: Ecriture,
    autres: RwSignal<Option<(Uuid, Vec<AutreSituationDto>)>>,
) -> impl IntoView {
    let nature = RwSignal::new(String::new());
    let choisi = RwSignal::new(String::new());
    let saisi = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    // Nature ou auteur changés : le choix et la saisie ne valent plus.
    Effect::new(move |_| {
        nature.track();
        eleve.track();
        choisi.set(String::new());
        saisi.set(String::new());
    });
    Effect::new(move |_| {
        if choisi.with(|c| c != AUTRE) {
            saisi.set(String::new());
        }
    });
    let procedures =
        LocalResource::new(|| async { session::client().discipline_procedures_en_cours().await });
    let incidents = LocalResource::new(|| async { session::client().discipline_file().await });
    let auteurs: Vec<_> = personnes_du_role(&d.personnes, "auteur_presume")
        .into_iter()
        .cloned()
        .collect();
    let mut options_auteurs = vec![(String::new(), "Choisir…".to_string())];
    options_auteurs.extend(
        auteurs
            .iter()
            .map(|p| (p.eleve_id.to_string(), format!("{} {}", p.prenom, p.nom))),
    );
    let lier = move |_| match corps_suite(
        &nature.get_untracked(),
        &objet_suite(&choisi.get_untracked(), &saisi.get_untracked()),
        &eleve.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_situation_lier_suite(situation, &corps)
                .await
                .map(|_| "Suite liée à la situation.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let dues: Vec<String> = d
        .suites_dues
        .iter()
        .map(|e| nom_personne(&d.personnes, *e))
        .collect();
    let liens: Vec<(String, String)> = d
        .liens
        .iter()
        .map(|l| {
            (
                libelle_lien(&l.nature),
                nom_personne(&d.personnes, l.eleve_id),
            )
        })
        .collect();
    let a_des_liens = !liens.is_empty();
    view! {
        <section class="ra-section" aria-labelledby="hd-suites">
            <h2 id="hd-suites" class="vs-section-titre">"Suites disciplinaires"</h2>
            <p class="texte-attenue">"Quand les faits sont établis, une suite disciplinaire reste à engager contre chaque auteur : le serveur la signale tant qu'elle n'est pas liée."</p>
            {(!dues.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Suite à engager".to_string()>
                    <ul>
                        {dues.iter().map(|n| view! { <li>{n.clone()}</li> }).collect_view()}
                    </ul>
                </Alerte>
            })}
            {(!a_des_liens).then(|| view! { <p class="texte-attenue">"Aucune suite liée."</p> })}
            <ul class="dis-personnes">
                {liens.into_iter().map(|(n, e)| view! {
                    <li class="dis-personne">{n}" · "{e}</li>
                }).collect_view()}
            </ul>
            <h3>"Lier une suite"</h3>
            <Selection id="hd-su-nature" libelle="Nature" valeur=nature options=avec_choisir(LIENS) requis=true/>
            <Selection id="hd-su-eleve" libelle="Auteur concerné" valeur=eleve options=options_auteurs requis=true/>
            {move || {
                // Liste quand le serveur la donne (incidents ouverts, procédures de l'auteur), avec saisie de secours.
                let (choix, refus): (Vec<(String, String)>, Option<ApiError>) = match nature.get().as_str() {
                    "incident" => match incidents.get() {
                        Some(Ok(l)) => (l.into_iter().map(|i| (i.id.to_string(), format!("{} · {}", i.numero, date_heure_paris(i.survenu_le)))).collect(), None),
                        Some(Err(e)) => (Vec::new(), Some(e)),
                        None => (Vec::new(), None),
                    },
                    "procedure" => {
                        let auteur = Uuid::parse_str(&eleve.get()).ok();
                        match procedures.get() {
                            Some(Ok(l)) => (l.into_iter().filter(|p| Some(p.eleve_id) == auteur).map(|p| (p.id.to_string(), p.numero)).collect(), None),
                            Some(Err(e)) => (Vec::new(), Some(e)),
                            None => (Vec::new(), None),
                        }
                    }
                    _ => (Vec::new(), None),
                };
                let refus = refus.map(|e| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Liste indisponible".to_string()><p>{e.message_utilisateur()}</p></Alerte>
                });
                let saisie = view! { <ChampTexte id="hd-su-saisie" libelle="Identifiant de l'incident ou de la procédure" valeur=saisi requis=true/> };
                if choix.is_empty() {
                    view! { {refus} {saisie} }.into_any()
                } else {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(choix);
                    o.push((AUTRE.to_string(), "Autre : saisir l'identifiant".to_string()));
                    view! {
                        <Selection id="hd-su-objet" libelle="Incident ou procédure" valeur=choisi options=o requis=true/>
                        {move || (choisi.get() == AUTRE).then(|| view! {
                            <ChampTexte id="hd-su-saisie" libelle="Identifiant de l'incident ou de la procédure" valeur=saisi requis=true/>
                        })}
                    }.into_any()
                }
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(lier)>"Lier la suite"</Bouton>
            </div>
            {(!auteurs.is_empty()).then(|| view! {
                <h3>"Autres situations d'un auteur présumé"</h3>
                <ul class="dis-personnes">
                    {auteurs.iter().map(|p| {
                        let e = p.eleve_id;
                        let voir = move |_| lecture.lancer(async move {
                            let l = session::client().discipline_autres_situations_auteur(situation, e).await?;
                            let _ = autres.try_set(Some((e, l)));
                            Ok("Autres situations chargées.".to_string())
                        });
                        view! {
                            <li class="dis-personne">
                                <strong>{format!("{} {}", p.prenom, p.nom)}</strong>
                                <div class="dis-actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(voir)>"Voir ses autres situations"</Bouton>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {move || autres.get().map(|(_, l)| if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucune autre situation pour cet élève."</p> }.into_any()
                } else {
                    view! {
                        <ul class="dis-personnes">
                            {l.into_iter().map(|a| view! {
                                <li class="dis-personne">
                                    <strong>{a.numero.clone()}</strong>" · "{libelle_nature(&a.nature)}" · "{libelle_etat_situation(&a.etat)}
                                    {a.faits_etablis.then_some(" · faits établis")}
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                })}
            })}
        </section>
    }
}

#[component]
fn Transmissions(
    situation: Uuid,
    d: SituationDetailDto,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let destinataire = RwSignal::new(String::new());
    let le = RwSignal::new(aujourdhui_texte());
    let reference = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let transmettre = move |_| match corps_transmission(
        &destinataire.get_untracked(),
        &le.get_untracked(),
        &reference.get_untracked(),
        &note.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_situation_transmettre(situation, &corps)
                .await
                .map(|_| "Transmission enregistrée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let direction = est_direction();
    view! {
        <section class="ra-section" aria-labelledby="hd-transmissions">
            <h2 id="hd-transmissions" class="vs-section-titre">"Transmissions"</h2>
            <p class="texte-attenue">"ScolIA n'envoie rien aux autorités : il garde la trace de la transmission que la direction a faite. Réservé à la direction."</p>
            {d.transmissions.is_empty().then(|| view! { <p class="texte-attenue">"Aucune transmission."</p> })}
            <ul class="dis-personnes">
                {d.transmissions.iter().map(|t| view! {
                    <li class="dis-personne">
                        <strong>{libelle_destinataire(&t.destinataire)}</strong>{format!(" · le {}", date_longue(t.transmise_le))}
                        {t.reference.clone().map(|r| format!(" · réf. {r}"))}
                        {t.note.clone().map(|n| view! { <p>{n}</p> })}
                    </li>
                }).collect_view()}
            </ul>
            {move || (ouverte && direction.get()).then(|| view! {
                <h3>"Enregistrer une transmission"</h3>
                <Selection id="hd-t-dest" libelle="Destinataire" valeur=destinataire options=avec_choisir(DESTINATAIRES) requis=true/>
                <ChampTexte id="hd-t-date" libelle="Transmise le" valeur=le genre="date" requis=true/>
                <ChampTexte id="hd-t-ref" libelle="Référence (facultatif)" valeur=reference/>
                <ZoneTexte id="hd-t-note" libelle="Note (facultatif)" valeur=note/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(transmettre)>"Enregistrer la transmission"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn Cloture(situation: Uuid, ecriture: Ecriture) -> impl IntoView {
    let issue = RwSignal::new(String::new());
    let bilan = RwSignal::new(String::new());
    let point = RwSignal::new(String::new());
    let confirmation = RwSignal::new(false);
    let clore = move |confirme: bool| match corps_cloture(
        &issue.get_untracked(),
        &bilan.get_untracked(),
        &point.get_untracked(),
    ) {
        Ok(corps) if confirme => ecriture.lancer(async move {
            session::client()
                .discipline_situation_clore(situation, &corps)
                .await
                .map(|_| "Situation close.".to_string())
        }),
        Ok(_) => confirmation.set(true),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="hd-cloture">
            <h2 id="hd-cloture" class="vs-section-titre">"Clore la situation"</h2>
            <p class="texte-attenue">"Une situation close garde un point de suivi : prévoyez quand vérifier que tout va bien."</p>
            <Selection id="hd-c-issue" libelle="Issue" valeur=issue options=avec_choisir(ISSUES) requis=true/>
            <ZoneTexte id="hd-c-bilan" libelle="Bilan" valeur=bilan requis=true/>
            <ChampTexte id="hd-c-point" libelle="Point de suivi le" valeur=point genre="date" requis=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| clore(false))>"Clore la situation"</Bouton>
            </div>
            <Confirmation ouvert=confirmation id="hd-c-conf".to_string() titre="Clore la situation ?".to_string()
                message="La situation passera en lecture : seul le point de suivi restera à faire.".to_string()
                libelle_confirmer="Clore" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| clore(true))/>
        </section>
    }
}

// ═══════════════════════════ Vue famille de l'élève cible ═══════════════════════════

/// Situations de harcèlement vues par la famille de l'élève cible (le serveur filtre ce qui est montré).
#[component]
pub fn SituationsFamille(eleve_id: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .discipline_situations_famille(eleve_id)
            .await
    });
    view! {
        {move || match liste.get() {
            None => ().into_any(),
            Some(Err(_)) => ().into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <h3>"Situation de harcèlement"</h3>
                {l.into_iter().map(|s| view! { <CarteSituationFamille s=s/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn CarteSituationFamille(s: SituationFamilleDto) -> impl IntoView {
    view! {
        <article class="dis-personne">
            <p>
                <strong>{s.numero.clone()}</strong>" "
                <Badge
                    libelle=if s.close { "Close" } else if s.prise_en_charge { "Prise en charge" } else { "Signalée" }
                    ton=if s.close { TonEtat::Neutre } else { TonEtat::Info }/>
            </p>
            {s.mesures.is_empty().then(|| view! { <p class="texte-attenue">"Aucune mesure de protection pour le moment."</p> })}
            <ul class="dis-personnes">
                {s.mesures.into_iter().map(|m| view! {
                    <li class="dis-personne">
                        <strong>{m.libelle.clone()}</strong>
                        {format!(" · du {}", date_longue(m.debut))}
                        {m.fin.map(|f| format!(" au {}", date_longue(f)))}
                    </li>
                }).collect_view()}
            </ul>
        </article>
    }
}
