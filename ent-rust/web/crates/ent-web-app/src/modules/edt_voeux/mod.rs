//! `/web/edt/voeux` : campagne de vœux des professeurs (socle 10, lot T6, EDT-140 à 146).
//! Professeur (`edt.voeux_saisir`) : ses vœux seulement. Direction et secrétariat
//! (`edt.voeux_gerer`) : campagne et synthèse ; l'arbitrage demande `edt.voeux_arbitrer`.
//! Le serveur contrôle tous les droits et toutes les règles.

pub mod modele;

use ent_types::edt_voeux::{ArbitrageVoeuBody, CampagneVoeuxDto, SyntheseVoeuxDto, VoeuEdtDto};
use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::edt_atelier::modele::{annee_par_defaut, JOURS};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::*;

type Noms = Vec<(Uuid, String)>;

#[component]
pub fn PageVoeuxEdt() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    let saisir = Memo::new(move |_| moteur.get().a("edt.voeux_saisir"));
    let gerer = Memo::new(move |_| moteur.get().a("edt.voeux_gerer"));
    let arbitrer = Memo::new(move |_| moteur.get().a("edt.voeux_arbitrer"));
    view! {
        <Title text="Vœux d'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Vœux des professeurs".to_string()
            sous_titre="Indisponibilités et souhaits avant la fabrication de l'emploi du temps. Un vœu n'est garanti que s'il est accepté comme impératif.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !saisir.get() && !gerer.get() => view! { <AccesRefuse message="Cette page est réservée aux professeurs et à la direction."/> }.into_any(),
            Some(Ok(_)) => view! {
                {saisir.get().then(|| view! { <EspaceProfesseur/> })}
                {gerer.get().then(|| view! { <EspaceDirection arbitrer=arbitrer.get()/> })}
            }.into_any(),
        }}
    }
}

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

fn avec_vide(vide: &str, mut l: Vec<(String, String)>) -> Vec<(String, String)> {
    l.insert(0, (String::new(), vide.to_string()));
    l
}

fn options_campagnes(l: &[CampagneVoeuxDto]) -> Vec<(String, String)> {
    l.iter()
        .map(|c| {
            (
                c.id.to_string(),
                format!("{} ({})", c.libelle, libelle_etat(&c.etat)),
            )
        })
        .collect()
}

async fn salles() -> Noms {
    // Sans la liste des salles, le reste de l'écran reste utilisable.
    session::client()
        .salles()
        .await
        .map(|l| l.into_iter().map(|s| (s.id, s.libelle)).collect())
        .unwrap_or_default()
}

fn ton(arbitrage: &str) -> TonEtat {
    match arbitrage {
        "accepte_dur" => TonEtat::Ok,
        "souple" => TonEtat::Info,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    }
}

fn entete_campagne(c: CampagneVoeuxDto) -> impl IntoView {
    let limite = c
        .limite_le
        .map(|d| format!("Saisie jusqu'au {} inclus.", date_fr(d)));
    view! {
        <p>
            <Badge libelle=format!("Campagne {}", libelle_etat(&c.etat))/>
        </p>
        {limite.map(|t| view! { <p>{t}</p> })}
        {(!c.consignes.is_empty()).then(|| view! { <p>{c.consignes}</p> })}
    }
}

// ───── Professeur ─────

#[component]
fn EspaceProfesseur() -> impl IntoView {
    let campagnes = LocalResource::new(|| async { session::client().edt_voeux_campagnes().await });
    view! {
        <section class="classe-section" aria-labelledby="voe-mes">
            <h2 id="voe-mes">"Mes vœux"</h2>
            {move || match campagnes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let l: Vec<CampagneVoeuxDto> = l.into_iter().filter(|c| c.etat != "brouillon").collect();
                    if l.is_empty() {
                        view! { <EtatVide titre="Aucune campagne" message="La direction n'a pas encore ouvert de campagne de vœux."/> }.into_any()
                    } else {
                        view! { <ChoixProfesseur campagnes=l/> }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn ChoixProfesseur(campagnes: Vec<CampagneVoeuxDto>) -> impl IntoView {
    let choisie = RwSignal::new(campagne_par_defaut(&campagnes));
    let options = options_campagnes(&campagnes);
    let campagnes = StoredValue::new(campagnes);
    view! {
        <Selection id="voe-campagne" libelle="Campagne" valeur=choisie options=options/>
        {move || {
            let id = choisie.get();
            campagnes
                .with_value(|l| l.iter().find(|c| c.id.to_string() == id).cloned())
                .map(|c| view! { <MaCampagne campagne=c/> })
        }}
    }
}

#[component]
fn MaCampagne(campagne: CampagneVoeuxDto) -> impl IntoView {
    let id = campagne.id;
    let ouverte = campagne.etat == "ouverte";
    let plafond = campagne.plafond;
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let mes = c.edt_voeux_mes(id).await?;
        let propositions = if ouverte {
            c.edt_voeux_reconduction(id).await?
        } else {
            Vec::new()
        };
        Ok::<_, ent_web_api::ApiError>((mes, propositions, salles().await))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        {entete_campagne(campagne.clone())}
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos vœux…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((mes, propositions, salles))) => view! {
                <MesVoeux campagne=id ouverte=ouverte plafond=plafond mes=mes propositions=propositions salles=salles ecr=ecr/>
            }.into_any(),
        }}
    }
}

/// Les signaux d'une saisie de vœu.
#[derive(Clone, Copy)]
struct Formulaire {
    en_modification: RwSignal<Option<Uuid>>,
    nature: RwSignal<String>,
    jour: RwSignal<String>,
    demi: RwSignal<String>,
    creneau: RwSignal<String>,
    creneau_fin: RwSignal<String>,
    valeur: RwSignal<String>,
    salle: RwSignal<String>,
    priorite: RwSignal<String>,
    motif: RwSignal<String>,
    commentaire: RwSignal<String>,
}

impl Formulaire {
    fn nouveau() -> Self {
        let vide = || RwSignal::new(String::new());
        Self {
            en_modification: RwSignal::new(None),
            nature: RwSignal::new("indisponibilite".to_string()),
            jour: vide(),
            demi: vide(),
            creneau: vide(),
            creneau_fin: vide(),
            valeur: vide(),
            salle: vide(),
            priorite: RwSignal::new("3".to_string()),
            motif: vide(),
            commentaire: vide(),
        }
    }

    fn lire(&self) -> Saisie {
        Saisie {
            nature: self.nature.get_untracked(),
            jour: self.jour.get_untracked(),
            demi: self.demi.get_untracked(),
            creneau: self.creneau.get_untracked(),
            creneau_fin: self.creneau_fin.get_untracked(),
            valeur: self.valeur.get_untracked(),
            salle: self.salle.get_untracked(),
            priorite: self.priorite.get_untracked(),
            motif: self.motif.get_untracked(),
            commentaire: self.commentaire.get_untracked(),
        }
    }

    fn remplir(&self, s: Saisie, voeu: Option<Uuid>) {
        self.en_modification.set(voeu);
        self.nature.set(s.nature);
        self.jour.set(s.jour);
        self.demi.set(s.demi);
        self.creneau.set(s.creneau);
        self.creneau_fin.set(s.creneau_fin);
        self.valeur.set(s.valeur);
        self.salle.set(s.salle);
        self.priorite.set(s.priorite);
        self.motif.set(s.motif);
        self.commentaire.set(s.commentaire);
    }

    fn vider(&self) {
        self.remplir(
            Saisie {
                nature: "indisponibilite".into(),
                priorite: "3".into(),
                ..Saisie::default()
            },
            None,
        );
    }
}

#[component]
fn MesVoeux(
    campagne: Uuid,
    ouverte: bool,
    plafond: i16,
    mes: Vec<VoeuEdtDto>,
    propositions: Vec<VoeuEdtDto>,
    salles: Noms,
    ecr: Ecriture,
) -> impl IntoView {
    let f = Formulaire::nouveau();
    let utilise = budget_utilise(&mes, None);
    let compteur = format!("{utilise} vœu(x) sur {plafond} utilisé(s). Les indisponibilités statutaires, le RCD et « rien à demander » ne comptent pas.");
    let liste = if mes.is_empty() {
        view! { <EtatVide titre="Aucun vœu" message="Si vous n'avez rien à demander, dites-le : vous ne serez pas relancé."/> }.into_any()
    } else {
        view! {
            <ul class="ui-liste">
                {mes.iter().map(|v| {
                    let id = v.id;
                    let saisie = Saisie::depuis(v);
                    let texte = resume(v, &salles);
                    let sujet = texte.clone();
                    let sujet_retrait = texte.clone();
                    view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal">
                                <span class="ui-liste__titre">{texte}</span>
                                {v.commentaire.clone().map(|c| view! { <span class="ui-liste__detail">{c}</span> })}
                                <span><Badge libelle=libelle_arbitrage(&v.arbitrage) ton=ton(&v.arbitrage)/></span>
                                {v.reponse.clone().map(|r| view! { <span class="ui-liste__detail">{format!("Réponse : {r}")}</span> })}
                                {v.satisfaction.as_deref().map(|s| {
                                    let raison = v.raison_code.as_deref().map(|r| format!(" ({})", r.replace('_', " "))).unwrap_or_default();
                                    view! { <span class="ui-liste__detail">{format!("Dans l'emploi du temps : {}{raison}", libelle_satisfaction(s))}</span> }
                                })}
                            </div>
                            {ouverte.then(|| view! {
                                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Modifier : {sujet}") on_click=Callback::new(move |_| f.remplir(saisie.clone(), Some(id)))>"Modifier"</Bouton>
                                <Bouton variante=Variante::Discret en_cours=ecr.en_cours libelle_accessible=format!("Retirer : {sujet_retrait}") on_click=Callback::new(move |_| ecr.lancer(async move {
                                    session::client().edt_voeu_retirer(id).await?;
                                    Ok("Vœu retiré.".to_string())
                                }))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
        .into_any()
    };
    let reprises = (!propositions.is_empty()).then(|| {
        view! {
            <h3>"Reprendre mes vœux de l'an dernier"</h3>
            <p>"Un vœu repris repart en attente d'arbitrage."</p>
            <ul class="ui-liste">
                {propositions.iter().map(|v| {
                    let source = v.id;
                    let texte = resume(v, &salles);
                    let sujet = format!("Reconduire : {texte}");
                    view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal"><span class="ui-liste__titre">{texte}</span></div>
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours libelle_accessible=sujet on_click=Callback::new(move |_| ecr.lancer(async move {
                                session::client().edt_voeu_reconduire(campagne, source).await?;
                                Ok("Vœu reconduit.".to_string())
                            }))>"Reconduire"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }
    });
    let mes_voeux = StoredValue::new(mes);
    view! {
        <p>{compteur}</p>
        <p class="texte-attenue">"Seuls les professeurs qui ont un service cette année peuvent saisir des vœux."</p>
        {liste}
        {reprises}
        {ouverte.then(|| view! { <SaisieVoeu campagne=campagne plafond=plafond mes=mes_voeux salles=salles.clone() f=f ecr=ecr/> })}
    }
}

#[component]
fn SaisieVoeu(
    campagne: Uuid,
    plafond: i16,
    mes: StoredValue<Vec<VoeuEdtDto>>,
    salles: Noms,
    f: Formulaire,
    ecr: Ecriture,
) -> impl IntoView {
    let salles = StoredValue::new(avec_vide(
        "Choisir une salle",
        salles
            .iter()
            .map(|s| (s.0.to_string(), s.1.clone()))
            .collect(),
    ));
    let jours = StoredValue::new(avec_vide(
        "Non précisé",
        JOURS
            .iter()
            .enumerate()
            .map(|(i, j)| ((i + 1).to_string(), (*j).to_string()))
            .collect(),
    ));
    let demis = StoredValue::new(avec_vide("Non précisée", paires(&DEMI_JOURNEES)));
    let motifs = StoredValue::new(avec_vide("Choisir un motif", paires(&MOTIFS)));
    let plein = move || {
        let sauf = f.en_modification.get();
        consomme_budget(&f.nature.get(), &f.motif.get())
            && mes.with_value(|l| budget_utilise(l, sauf)) >= usize::try_from(plafond).unwrap_or(0)
    };
    let envoyer = move |_| {
        let voeu = f.en_modification.get_untracked();
        let b = corps(&f.lire());
        ecr.lancer(async move {
            let b = match b {
                Ok(b) => b,
                Err(m) => return Ok(m),
            };
            let c = session::client();
            match voeu {
                Some(id) => {
                    c.edt_voeu_modifier(id, &b).await?;
                    Ok("Vœu modifié.".to_string())
                }
                None => {
                    c.edt_voeu_poser(campagne, &b).await?;
                    Ok("Vœu enregistré.".to_string())
                }
            }
        });
    };
    view! {
        <fieldset>
            <legend>{move || if f.en_modification.get().is_some() { "Modifier un vœu" } else { "Ajouter un vœu" }}</legend>
            <Selection id="voe-nature" libelle="Type de vœu" valeur=f.nature options=paires(&NATURES)/>
            {move || {
                let n = f.nature.get();
                let c = champs(&n);
                view! {
                    {c.motif.then(|| view! { <Selection id="voe-motif" libelle="Motif (jamais de santé)" valeur=f.motif options=motifs.get_value()/> })}
                    {c.jour.then(|| view! { <Selection id="voe-jour" libelle="Jour" valeur=f.jour options=jours.get_value()/> })}
                    {c.demi.then(|| view! { <Selection id="voe-demi" libelle="Demi-journée" valeur=f.demi options=demis.get_value()/> })}
                    {c.creneaux.then(|| view! {
                        <ChampTexte id="voe-creneau" libelle="Créneau (code, par exemple M2)" valeur=f.creneau/>
                        <ChampTexte id="voe-creneau-fin" libelle="Jusqu'au créneau (facultatif)" valeur=f.creneau_fin/>
                    })}
                    {c.valeur.then(|| view! { <ChampTexte id="voe-valeur" libelle={bornes_valeur(&n).2} genre="number" valeur=f.valeur/> })}
                    {c.salle.then(|| view! { <Selection id="voe-salle" libelle="Salle" valeur=f.salle options=salles.get_value()/> })}
                    {c.details.then(|| view! {
                        <Selection id="voe-priorite" libelle="Priorité" valeur=f.priorite options=paires(&PRIORITES)/>
                        <ZoneTexte id="voe-commentaire" libelle="Commentaire" valeur=f.commentaire aide="300 caractères au plus. Rien de médical ni de privé."/>
                    })}
                }
            }}
            {move || plein().then(|| view! { <p role="status">"Plafond atteint : retirez un vœu avant d'en ajouter un de ce type."</p> })}
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
            {move || f.en_modification.get().is_some().then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| f.vider())>"Abandonner la modification"</Bouton>
            })}
        </fieldset>
    }
}

// ───── Direction ─────

#[component]
fn EspaceDirection(arbitrer: bool) -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>((c.edt_voeux_campagnes().await?, c.annees_statut().await?))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    // Gardée hors du rechargement : on reste sur la campagne que l'on traite.
    let choisie = RwSignal::new(String::new());
    view! {
        <section class="classe-section" aria-labelledby="voe-dir">
            <h2 id="voe-dir">"Campagnes de vœux"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((campagnes, annees))) => {
                    if !campagnes.iter().any(|c| c.id.to_string() == choisie.get_untracked()) {
                        choisie.set(campagne_par_defaut(&campagnes));
                    }
                    let options = options_campagnes(&campagnes);
                    let vide = campagnes.is_empty();
                    let campagnes = StoredValue::new(campagnes);
                    view! {
                        {if vide {
                            view! { <EtatVide titre="Aucune campagne" message="Créez une campagne, puis ouvrez-la aux professeurs."/> }.into_any()
                        } else {
                            view! {
                                <Selection id="voe-dir-campagne" libelle="Campagne" valeur=choisie options=options/>
                                {move || {
                                    let id = choisie.get();
                                    campagnes
                                        .with_value(|l| l.iter().find(|c| c.id.to_string() == id).cloned())
                                        .map(|c| view! { <GestionCampagne campagne=c arbitrer=arbitrer ecr=ecr/> })
                                }}
                            }.into_any()
                        }}
                        <NouvelleCampagne annees=annees ecr=ecr/>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn NouvelleCampagne(annees: Vec<AnneeStatutDto>, ecr: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(annee_par_defaut(&annees));
    let [libelle, consignes, limite] = [(); 3].map(|()| RwSignal::new(String::new()));
    let plafond = RwSignal::new("5".to_string());
    let options = annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect::<Vec<_>>();
    let creer = move |_| {
        let b = corps_campagne(
            &annee.get_untracked(),
            &libelle.get_untracked(),
            &consignes.get_untracked(),
            &plafond.get_untracked(),
            &limite.get_untracked(),
        );
        ecr.lancer(async move {
            let b = match b {
                Ok(b) => b,
                Err(m) => return Ok(m),
            };
            session::client().edt_voeux_creer_campagne(&b).await?;
            Ok("Campagne créée en brouillon : ouvrez-la pour inviter les professeurs.".to_string())
        });
    };
    view! {
        <fieldset>
            <legend>"Nouvelle campagne"</legend>
            <Selection id="voe-n-annee" libelle="Année" valeur=annee options=options/>
            <ChampTexte id="voe-n-libelle" libelle="Intitulé" valeur=libelle/>
            <ZoneTexte id="voe-n-consignes" libelle="Consignes aux professeurs" valeur=consignes aide="600 caractères au plus."/>
            <ChampTexte id="voe-n-plafond" libelle="Nombre de vœux au plus par professeur (1 à 20)" genre="number" valeur=plafond/>
            <ChampTexte id="voe-n-limite" libelle="Date limite de saisie" genre="date" valeur=limite/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(creer)>"Créer la campagne"</Bouton>
        </fieldset>
    }
}

#[component]
fn GestionCampagne(campagne: CampagneVoeuxDto, arbitrer: bool, ecr: Ecriture) -> impl IntoView {
    let id = campagne.id;
    let brouillon = campagne.etat == "brouillon";
    let ouverte = campagne.etat == "ouverte";
    let confirmer = RwSignal::new(false);
    let retardataires = RwSignal::new(Vec::<String>::new());
    // La relance ne recharge pas la page : la liste des retardataires doit rester affichée.
    let relance = Ecriture::nouveau(Callback::new(|_| ()));
    let ouvrir = move |_| {
        ecr.lancer(async move {
            session::client().edt_voeux_ouvrir(id).await?;
            Ok("Campagne ouverte.".to_string())
        });
    };
    let relancer = move |_| {
        relance.lancer(async move {
            let r = session::client().edt_voeux_relancer(id).await?;
            let n = r.retardataires.len();
            retardataires.set(r.retardataires_noms);
            Ok(format!(
                "{n} professeur(s) relancé(s), {} réponse(s) sur {}.",
                r.repondants, r.concernes
            ))
        });
    };
    let clore = move |_| {
        ecr.lancer(async move {
            session::client().edt_voeux_clore(id).await?;
            Ok("Campagne close : les vœux sont figés.".to_string())
        });
    };
    view! {
        {entete_campagne(campagne.clone())}
        {brouillon.then(|| view! { <Bouton en_cours=ecr.en_cours on_click=Callback::new(ouvrir)>"Ouvrir la campagne"</Bouton> })}
        {ouverte.then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=relance.en_cours on_click=Callback::new(relancer)>"Relancer les professeurs sans réponse"</Bouton>
            <Bouton variante=Variante::Danger en_cours=ecr.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Clore la campagne"</Bouton>
            <Confirmation
                ouvert=confirmer
                id="voe-clore"
                titre="Clore la campagne ?"
                message="Plus aucun vœu ne pourra être saisi, modifié ni arbitré. Les vœux encore en attente le resteront."
                libelle_confirmer="Clore"
                danger=true
                on_confirmer=Callback::new(clore)
            />
        })}
        <RetourEcriture ecriture=relance/>
        {move || retardataires.with(|l| (!l.is_empty()).then(|| view! {
            <h3>"Sans réponse"</h3>
            <ul>{l.iter().map(|n| view! { <li>{n.clone()}</li> }).collect_view()}</ul>
        }))}
        {(!brouillon).then(|| view! { <Synthese campagne=id arbitrer={arbitrer && ouverte}/> })}
    }
}

#[component]
fn Synthese(campagne: Uuid, arbitrer: bool) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let s = c.edt_voeux_synthese(campagne).await?;
        let v = c.edt_voeux_campagne(campagne).await?;
        Ok::<_, ent_web_api::ApiError>((s, v, salles().await))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la synthèse…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((s, voeux, salles))) => view! {
                <Bilan synthese=s voeux=voeux salles=salles arbitrer=arbitrer ecr=ecr/>
            }.into_any(),
        }}
    }
}

#[component]
fn Bilan(
    synthese: SyntheseVoeuxDto,
    voeux: Vec<VoeuEdtDto>,
    salles: Noms,
    arbitrer: bool,
    ecr: Ecriture,
) -> impl IntoView {
    let chiffres = format!(
        "{} réponse(s) sur {} professeur(s), {} vœu(x) en attente d'arbitrage.",
        synthese.repondants, synthese.concernes, synthese.en_attente
    );
    let nom = |id: Uuid| {
        synthese
            .par_agent
            .iter()
            .find(|l| l.agent_user_id == id)
            .map_or_else(|| "Professeur".to_string(), |l| l.nom.clone())
    };
    let texte_voeu = |id: Uuid| {
        voeux
            .iter()
            .find(|v| v.id == id)
            .map_or_else(|| "vœu retiré".to_string(), |v| resume(v, &salles))
    };
    let contradictions: Vec<String> = synthese
        .contradictions
        .iter()
        .map(|c| {
            format!(
                "{} : « {} » et « {} »",
                nom(c.agent_user_id),
                texte_voeu(c.voeu_a),
                texte_voeu(c.voeu_b)
            )
        })
        .collect();
    // Par professeur (ordre alphabétique de la synthèse), les vœux en attente d'abord.
    let par_agent: Vec<(String, Vec<VoeuEdtDto>)> = synthese
        .par_agent
        .iter()
        .map(|l| {
            let mut v: Vec<VoeuEdtDto> = voeux
                .iter()
                .filter(|v| v.agent_user_id == l.agent_user_id && v.nature != "aucun")
                .cloned()
                .collect();
            v.sort_by_key(|v| v.arbitrage != "en_attente");
            let titre = format!(
                "{} : {} vœu(x), {} statutaire(s), {} en attente",
                l.nom, l.nb_voeux, l.nb_statutaires, l.nb_en_attente
            );
            (titre, v)
        })
        .collect();
    let plages: Vec<String> = synthese.plages_demandees.iter().map(ligne_plage).collect();
    view! {
        <p>{chiffres}</p>
        {(!contradictions.is_empty()).then(|| view! {
            <h3>"Contradictions"</h3>
            <ul>{contradictions.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
        })}
        {(!plages.is_empty()).then(|| view! {
            <h3>"Plages les plus demandées"</h3>
            <ul>{plages.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
        })}
        {par_agent.into_iter().map(|(titre, v)| view! {
            <h3>{titre}</h3>
            <ul class="ui-liste">
                {v.into_iter().map(|v| {
                    let texte = resume(&v, &salles);
                    view! { <UnVoeu voeu=v texte=texte arbitrer=arbitrer ecr=ecr/> }
                }).collect_view()}
            </ul>
        }).collect_view()}
    }
}

#[component]
fn UnVoeu(voeu: VoeuEdtDto, texte: String, arbitrer: bool, ecr: Ecriture) -> impl IntoView {
    let id = voeu.id;
    let reponse = RwSignal::new(voeu.reponse.clone().unwrap_or_default());
    let decider = move |decision: &'static str| {
        let r = reponse.get_untracked().trim().to_string();
        ecr.lancer(async move {
            if decision == "refuse" && r.is_empty() {
                return Ok("Écrivez une réponse au professeur pour refuser.".to_string());
            }
            if r.chars().count() > 300 {
                return Ok("La réponse est limitée à 300 caractères.".to_string());
            }
            let b = ArbitrageVoeuBody {
                decision: decision.to_string(),
                reponse: (!r.is_empty()).then_some(r),
            };
            session::client().edt_voeu_arbitrer(id, &b).await?;
            Ok("Arbitrage enregistré.".to_string())
        });
    };
    let sujet = StoredValue::new(texte.clone());
    let dire = move |action: &str| sujet.with_value(|s| format!("{action} : {s}"));
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{texte}</span>
                <span class="ui-liste__detail">{format!("Priorité {}", voeu.priorite)}</span>
                {voeu.commentaire.clone().map(|c| view! { <span class="ui-liste__detail">{c}</span> })}
                <span><Badge libelle=libelle_arbitrage(&voeu.arbitrage) ton=ton(&voeu.arbitrage)/></span>
                {(!arbitrer).then(|| voeu.reponse.clone().map(|r| view! { <span class="ui-liste__detail">{format!("Réponse : {r}")}</span> }))}
            </div>
            {arbitrer.then(|| view! {
                <ChampTexte id=format!("voe-rep-{id}") libelle="Réponse au professeur (obligatoire pour refuser)" valeur=reponse/>
                <Bouton en_cours=ecr.en_cours libelle_accessible=dire("Accepter comme impératif") on_click=Callback::new(move |_| decider("accepte_dur"))>"Impératif"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours libelle_accessible=dire("Retenir comme souhait") on_click=Callback::new(move |_| decider("souple"))>"Souhait"</Bouton>
                <Bouton variante=Variante::Danger en_cours=ecr.en_cours libelle_accessible=dire("Refuser") on_click=Callback::new(move |_| decider("refuse"))>"Refuser"</Bouton>
            })}
        </li>
    }
}
