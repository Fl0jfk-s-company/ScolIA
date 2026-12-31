//! Conseil de discipline (socle 13, lots D5 et D6) : tâches, membres de l'instance, planification d'une séance.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Tâches du conseil | `/web/discipline/conseil` | `discipline.conseil.gerer` |
//! | Membres | `/web/discipline/conseil/membres` | idem |
//! | Planifier une séance | `/web/discipline/conseil/nouvelle` | direction |
//!
//! La séance est dans `conseil_seance`, la procédure, le dossier des membres et les recours dans `conseil_suites`.
//! Aucune règle métier ici : le serveur décide, l'écran montre son refus tel quel.

use super::ReserveDirection;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use ent_types::discipline_d3::DecisionBody;
use ent_web_api::discipline_d5::{AvisVue, MembreBody, MembreVue, SeanceBody, SeanceVue};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_d3::{
    corps_decision, date_optionnelle, options, SaisieDecision, CATEGORIES_SANCTION,
    SERVICES_ANNEXES, SURSIS,
};
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue, paris_vers_utc};

pub(super) const RACINE: &str = "/web/discipline/conseil";

pub(super) const QUALITES_MEMBRE: &[(&str, &str)] = &[
    ("president", "Chef d'établissement, président"),
    ("adjoint", "Adjoint du chef d'établissement"),
    ("cpe", "Conseiller principal d'éducation"),
    ("gestionnaire", "Adjoint gestionnaire"),
    (
        "personnel_enseignement",
        "Personnel d'enseignement et d'éducation",
    ),
    (
        "personnel_atss",
        "Personnel administratif, technique, social ou de santé",
    ),
    ("parent", "Représentant des parents d'élèves"),
    ("eleve", "Représentant des élèves"),
];
const FORMATIONS: &[(&str, &str)] = &[("college", "Collège"), ("lycee", "Lycée")];
const INSTANCES: &[(&str, &str)] = &[
    ("conseil", "Conseil de discipline de l'établissement"),
    (
        "conseil_departemental",
        "Conseil de discipline départemental",
    ),
];
const ETATS_SEANCE: &[(&str, &str)] = &[
    ("planifiee", "Planifiée"),
    ("ouverte", "Ouverte"),
    ("tenue", "Tenue"),
    ("reportee", "Reportée"),
    ("annulee", "Annulée"),
];

/// Libellé d'un code d'une liste fermée ; code inconnu affiché tel quel.
pub(super) fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub(super) fn libelle_etat_seance(code: &str) -> String {
    libelle(ETATS_SEANCE, code)
}

pub(super) fn libelle_formation(code: &str) -> String {
    libelle(FORMATIONS, code)
}

/// Options précédées d'un choix vide.
pub(super) fn avec_vide(vide: &str, liste: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once((String::new(), vide.to_string()))
        .chain(options(liste))
        .collect()
}

pub(super) fn texte(brut: &str) -> Option<String> {
    let t = brut.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub(super) fn date_requise(brut: &str) -> Result<NaiveDate, &'static str> {
    date_optionnelle(brut)?.ok_or("La date est obligatoire.")
}

/// Champ `datetime-local` (heure de Paris) vers un instant UTC.
pub(super) fn instant(brut: &str) -> Result<DateTime<Utc>, &'static str> {
    NaiveDateTime::parse_from_str(brut.trim(), "%Y-%m-%dT%H:%M")
        .map(paris_vers_utc)
        .map_err(|_| "La date et l'heure de la séance sont obligatoires.")
}

pub(super) fn lien_seance(id: Uuid) -> String {
    format!("{RACINE}/seances/{id}")
}

pub(super) fn lien_procedure_conseil(id: Uuid) -> String {
    format!("/web/discipline/procedures/{id}/conseil")
}

pub(super) fn lien_recours(sanction: Uuid) -> String {
    format!("{RACINE}/recours/{sanction}")
}

// ═══════════════════════════ Sanction saisie (décision, réforme) ═══════════════════════════

#[derive(Clone, Copy)]
pub struct ChampsSanction {
    pub categorie: RwSignal<String>,
    pub duree: RwSignal<String>,
    pub service: RwSignal<String>,
    pub debut: RwSignal<String>,
    pub heures: RwSignal<String>,
    pub sursis: RwSignal<String>,
    pub sursis_jours: RwSignal<String>,
    pub revocable: RwSignal<String>,
    pub alternative: RwSignal<bool>,
    pub motivation: RwSignal<String>,
}

impl ChampsSanction {
    pub fn nouveau() -> Self {
        Self {
            categorie: RwSignal::new(String::new()),
            duree: RwSignal::new(String::new()),
            service: RwSignal::new(String::new()),
            debut: RwSignal::new(String::new()),
            heures: RwSignal::new(String::new()),
            sursis: RwSignal::new("aucun".to_string()),
            sursis_jours: RwSignal::new(String::new()),
            revocable: RwSignal::new(String::new()),
            alternative: RwSignal::new(false),
            motivation: RwSignal::new(String::new()),
        }
    }

    /// Le corps envoyé ; `vote` impose la catégorie et la durée adoptées.
    pub fn corps(&self, vote: Option<(String, Option<i16>)>) -> Result<DecisionBody, &'static str> {
        let (categorie, duree) = match vote {
            Some((c, d)) => (c, d.map(|n| n.to_string()).unwrap_or_default()),
            None => (self.categorie.get_untracked(), self.duree.get_untracked()),
        };
        corps_decision(&SaisieDecision {
            categorie,
            service: self.service.get_untracked(),
            duree_jours: duree,
            debut: self.debut.get_untracked(),
            heures: self.heures.get_untracked(),
            sursis: self.sursis.get_untracked(),
            sursis_jours: self.sursis_jours.get_untracked(),
            revocable_jusqu_au: self.revocable.get_untracked(),
            alternative_proposee: self.alternative.get_untracked(),
            motivation: self.motivation.get_untracked(),
        })
    }
}

#[component]
pub(super) fn FormulaireSanction(
    prefixe: String,
    champs: ChampsSanction,
    /// Faux quand la catégorie et la durée viennent du vote.
    avec_categorie: bool,
) -> impl IntoView {
    let c = champs;
    view! {
        {avec_categorie.then(|| view! {
            <Selection id=format!("{prefixe}-categorie") libelle="Sanction".to_string() valeur=c.categorie
                options=avec_vide("Choisir…", CATEGORIES_SANCTION)/>
            <ChampTexte id=format!("{prefixe}-duree") libelle="Durée en jours (exclusion temporaire)".to_string()
                valeur=c.duree genre="number"/>
        })}
        <Selection id=format!("{prefixe}-service") libelle="Service annexe".to_string() valeur=c.service
            options=options(SERVICES_ANNEXES)/>
        <ChampTexte id=format!("{prefixe}-debut") libelle="Début d'exécution".to_string() valeur=c.debut genre="date"/>
        <ChampTexte id=format!("{prefixe}-heures") libelle="Heures de responsabilisation".to_string()
            valeur=c.heures genre="number"/>
        <Selection id=format!("{prefixe}-sursis") libelle="Sursis".to_string() valeur=c.sursis options=options(SURSIS)/>
        <ChampTexte id=format!("{prefixe}-sursis-jours") libelle="Jours avec sursis (sursis partiel)".to_string()
            valeur=c.sursis_jours genre="number"/>
        <ChampTexte id=format!("{prefixe}-revocable") libelle="Sursis révocable jusqu'au".to_string()
            valeur=c.revocable genre="date"/>
        <Case id=format!("{prefixe}-alternative") libelle="Une mesure de responsabilisation a été proposée en alternative".to_string()
            coche=c.alternative/>
        <ZoneTexte id=format!("{prefixe}-motivation") libelle="Motivation (lue par la famille)".to_string()
            valeur=c.motivation requis=true/>
    }
}

// ═══════════════════════════════════ Tâches ═══════════════════════════════════

#[component]
pub fn PageConseil() -> impl IntoView {
    let taches =
        LocalResource::new(|| async { session::client().discipline_conseil_taches().await });
    let avis = LocalResource::new(|| async {
        session::client()
            .discipline_conseil_decisions_apres_avis()
            .await
    });
    view! {
        <Title text="Conseil de discipline"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Conseil de discipline".to_string()
            sous_titre="Séances à tenir, copies au recteur et recours en attente. Une saisine se fait depuis le dossier d'une procédure.".to_string()
        >
            <ReserveDirection><LienBouton href="/web/discipline/conseil/nouvelle" variante=Variante::Primaire>"Planifier une séance"</LienBouton></ReserveDirection>
            <LienBouton href="/web/discipline/conseil/membres" variante=Variante::Secondaire>"Membres"</LienBouton>
            <LienBouton href="/web/discipline/procedures" variante=Variante::Secondaire>"Procédures"</LienBouton>
        </EnTetePage>
        {move || match taches.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des tâches du conseil…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| taches.refetch())/>
            }.into_any(),
            Some(Ok(t)) => view! {
                <h2 class="dis-titre-section">"Séances à venir ou ouvertes"</h2>
                <ListeSeances seances=t.seances_a_venir vide="Aucune séance planifiée."/>
                <h2 class="dis-titre-section">"Copies au recteur à envoyer"</h2>
                <ListeSeances seances=t.copies_recteur_dues vide="Aucune copie en attente."/>
                <h2 class="dis-titre-section">"Recours à trancher"</h2>
                {if t.recours_a_trancher.is_empty() {
                    view! { <p class="texte-attenue">"Aucun recours en attente."</p> }.into_any()
                } else {
                    view! {
                        <ul class="dis-personnes">
                            {t.recours_a_trancher.into_iter().map(|r| {
                                let due = r.decision_due_le.map(|d| format!(" · décision due le {}", date_longue(d))).unwrap_or_default();
                                view! {
                                    <li class="dis-personne">
                                        <a href=lien_recours(r.sanction_id)>{format!("Recours formé le {}{due}", date_longue(r.forme_le))}</a>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            }.into_any(),
        }}
        {move || match avis.get() {
            // Dans le public, le conseil décide : le serveur refuse cette liste, il n'y a rien à montrer.
            None | Some(Err(ApiError::Conflit(_))) => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <DecisionsAttendues avis=l/> }.into_any(),
        }}
    }
}

#[component]
fn DecisionsAttendues(avis: Vec<AvisVue>) -> impl IntoView {
    if avis.is_empty() {
        return ().into_any();
    }
    view! {
        <h2 class="dis-titre-section">"Décisions à prendre après avis"</h2>
        <ul class="dis-personnes">
            {avis.into_iter().map(|a| view! {
                <li class="dis-personne">
                    <a href=lien_procedure_conseil(a.procedure_id)>
                        {format!("Avis de la séance {} rendu le {}", a.seance_numero, date_longue(a.rendu_le))}
                    </a>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn ListeSeances(seances: Vec<SeanceVue>, vide: &'static str) -> impl IntoView {
    if seances.is_empty() {
        return view! { <p class="texte-attenue">{vide}</p> }.into_any();
    }
    view! {
        <ul class="dis-personnes">
            {seances.into_iter().map(|s| view! {
                <li class="dis-personne">
                    <p>
                        <a href=lien_seance(s.id)>{s.numero.clone()}</a>
                        {format!(" · {} · {}", date_heure_paris(s.debut), s.lieu)}" "
                        <Badge libelle=libelle_etat_seance(&s.etat) ton=TonEtat::Neutre/>
                    </p>
                    {s.copie_recteur_due_le.filter(|_| s.copie_recteur_le.is_none()).map(|d| view! {
                        <p class="texte-attenue">{format!("Copie au recteur due le {}", date_longue(d))}</p>
                    })}
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

// ═══════════════════════════════════ Membres ═══════════════════════════════════

#[component]
pub fn PageMembresConseil() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let membres = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_conseil_membres(None).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Membres du conseil de discipline"/>
        <EnTetePage surtitre="Conseil de discipline".to_string() titre="Membres".to_string()>
            <LienBouton href=RACINE variante=Variante::Secondaire>"Tâches du conseil"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match membres.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des membres…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <Membres membres=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Membres(membres: Vec<MembreVue>, ecriture: Ecriture) -> impl IntoView {
    let titulaires: Vec<(String, String)> =
        std::iter::once((String::new(), "Titulaire".to_string()))
            .chain(membres.iter().filter(|m| m.titulaire).map(|m| {
                (
                    m.id.to_string(),
                    format!(
                        "Suppléant de {} ({})",
                        m.nom.clone().unwrap_or_default(),
                        libelle(QUALITES_MEMBRE, &m.qualite)
                    ),
                )
            }))
            .collect();
    view! {
        {membres.is_empty().then(|| view! {
            <EtatVide titre="Aucun membre" message="Ajoutez les membres élus ou désignés du conseil."/>
        })}
        <ul class="dis-personnes">
            {membres.into_iter().map(|m| view! { <LigneMembre m=m ecriture=ecriture/> }).collect_view()}
        </ul>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            ecriture.lancer(async move {
                let (ajoutes, ecartes) = session::client().discipline_conseil_reprendre_elus().await?;
                Ok(format!("{ajoutes} membre(s) repris des instances, {ecartes} à saisir à la main (suppléants, direction, compte absent)."))
            });
        })>"Reprendre les élus des instances"</Bouton>
        <AjoutMembre titulaires=titulaires ecriture=ecriture/>
    }
}

#[component]
fn LigneMembre(m: MembreVue, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let ouvert = RwSignal::new(false);
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let confirmer = move |_| match date_requise(&fin.get()) {
        Ok(d) => {
            ouvert.set(false);
            let m = motif.get();
            ecriture.lancer(async move {
                session::client()
                    .discipline_conseil_terminer_membre(id, d, m.trim())
                    .await
                    .map(|_| "Mandat terminé.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let suppleance = if m.titulaire {
        "titulaire"
    } else {
        "suppléant"
    };
    view! {
        <li class="dis-personne">
            <p><strong>{m.nom.clone().unwrap_or_else(|| "Membre sans nom".to_string())}</strong>
                {format!(" — {} ({suppleance})", libelle(QUALITES_MEMBRE, &m.qualite))}</p>
            <p class="texte-attenue">
                {format!("Depuis le {}", date_longue(m.debut))}
                {m.fin.map(|f| format!(" · fin le {}", date_longue(f)))}
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Terminer le mandat"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Terminer le mandat".to_string() id=format!("cd-fin-{id}")>
                <ChampTexte id=format!("cd-fin-date-{id}") libelle="Dernier jour".to_string() valeur=fin genre="date" requis=true/>
                <ZoneTexte id=format!("cd-fin-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Terminer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn AjoutMembre(titulaires: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let qualite = RwSignal::new(String::new());
    let suppleant_de = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<String>);
    let ajouter = move |_| {
        let corps = (|| -> Result<_, &'static str> {
            let user_id = Uuid::parse_str(compte.get().trim()).map_err(|_| {
                "Choisissez la personne (ou saisissez l'identifiant de son compte)."
            })?;
            if qualite.get().is_empty() {
                return Err("Choisissez la qualité.");
            }
            Ok(MembreBody {
                user_id,
                qualite: qualite.get(),
                suppleant_de: Uuid::parse_str(&suppleant_de.get()).ok(),
                debut: date_optionnelle(&debut.get())?,
                fin: date_optionnelle(&fin.get())?,
            })
        })();
        match corps {
            Ok(b) => ecriture.lancer(async move {
                session::client()
                    .discipline_conseil_ajouter_membre(&b)
                    .await
                    .map(|_| "Membre ajouté.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="cd-ajout">
            <h2 id="cd-ajout" class="dis-titre-section">"Ajouter un membre"</h2>
            <RecherchePersonnel id="cd-membre-q" libelle="Rechercher un personnel" action="Choisir"
                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| {
                    compte.set(id.to_string());
                    choisi.set(Some(nom));
                })/>
            {move || choisi.get().map(|n| view! { <p role="status">{format!("Personne choisie : {n}")}</p> })}
            <ChampTexte id="cd-membre-compte".to_string() libelle="Parent ou élève : identifiant du compte".to_string()
                valeur=compte
                aide="Rempli tout seul pour un personnel. La recherche par nom des parents et des élèves n'existe pas encore.".to_string()/>
            <Selection id="cd-membre-qualite".to_string() libelle="Qualité".to_string() valeur=qualite
                options=avec_vide("Choisir…", QUALITES_MEMBRE)/>
            <Selection id="cd-membre-suppleant".to_string() libelle="Titulaire ou suppléant".to_string()
                valeur=suppleant_de options=titulaires/>
            <ChampTexte id="cd-membre-debut".to_string() libelle="Début (vide : aujourd'hui)".to_string() valeur=debut genre="date"/>
            <ChampTexte id="cd-membre-fin".to_string() libelle="Fin (facultatif)".to_string() valeur=fin genre="date"/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
        </section>
    }
}

// ═══════════════════════════════════ Planifier ═══════════════════════════════════

#[component]
pub fn PagePlanifierSeance() -> impl IntoView {
    let moteur = use_droits_moteur();
    let procedures =
        LocalResource::new(|| async { session::client().discipline_procedures_en_cours().await });
    let cree = RwSignal::new(None::<SeanceVue>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let peut = move || moteur.get().a("discipline.conseil.gerer");
    view! {
        <Title text="Planifier un conseil de discipline"/>
        <EnTetePage surtitre="Conseil de discipline".to_string() titre="Planifier une séance".to_string()>
            <LienBouton href=RACINE variante=Variante::Secondaire>"Tâches du conseil"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || cree.get().map(|s| view! {
            <Alerte niveau=Niveau::Succes titre=format!("Séance {} planifiée", s.numero)>
                <p><a href=lien_seance(s.id)>"Arrêter la composition et convoquer"</a></p>
            </Alerte>
        })}
        {move || match procedures.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des procédures…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| procedures.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let saisies: Vec<(Uuid, String)> = l
                    .into_iter()
                    .filter(|p| p.etat == "conseil_saisi")
                    .map(|p| (p.id, format!("{} — {}", p.numero, p.eleve)))
                    .collect();
                if saisies.is_empty() {
                    view! {
                        <EtatVide titre="Aucune procédure à inscrire" message="Saisissez d'abord le conseil depuis le dossier d'une procédure."/>
                    }.into_any()
                } else if peut() {
                    view! { <FormulaireSeance saisies=saisies cree=cree ecriture=ecriture/> }.into_any()
                } else {
                    view! { <p class="texte-attenue">"La planification est réservée à la direction."</p> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn FormulaireSeance(
    saisies: Vec<(Uuid, String)>,
    cree: RwSignal<Option<SeanceVue>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let instance = RwSignal::new("conseil".to_string());
    let formation = RwSignal::new("college".to_string());
    let debut = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let delocalisation = RwSignal::new(String::new());
    let cases: Vec<(Uuid, String, RwSignal<bool>)> = saisies
        .into_iter()
        .map(|(id, l)| (id, l, RwSignal::new(false)))
        .collect();
    let choix: StoredValue<Vec<(Uuid, RwSignal<bool>)>> =
        StoredValue::new(cases.iter().map(|(id, _, c)| (*id, *c)).collect());
    let planifier = move |_| {
        let procedures: Vec<Uuid> = choix
            .get_value()
            .into_iter()
            .filter(|(_, c)| c.get_untracked())
            .map(|(id, _)| id)
            .collect();
        if procedures.is_empty() {
            ecriture
                .erreur
                .set(Some("Cochez au moins une procédure.".to_string()));
            return;
        }
        let quand = match instant(&debut.get()) {
            Ok(q) => q,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let b = SeanceBody {
            instance: instance.get(),
            formation: formation.get(),
            debut: quand,
            lieu: lieu.get().trim().to_string(),
            delocalisation_motif: texte(&delocalisation.get()),
            procedures,
        };
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_planifier(&b)
                .await
                .map(|s| {
                    let message = format!("Séance {} planifiée.", s.numero);
                    cree.set(Some(s));
                    message
                })
        });
    };
    view! {
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Procédures inscrites"</legend>
            {cases.into_iter().map(|(id, l, c)| view! { <Case id=format!("cd-proc-{id}") libelle=l coche=c/> }).collect_view()}
        </fieldset>
        <Selection id="cd-instance".to_string() libelle="Instance".to_string() valeur=instance options=options(INSTANCES)/>
        <Selection id="cd-formation".to_string() libelle="Formation".to_string() valeur=formation options=options(FORMATIONS)/>
        <ChampTexte id="cd-debut".to_string() libelle="Date et heure (heure de Paris)".to_string() valeur=debut
            genre="datetime-local" requis=true/>
        <ChampTexte id="cd-lieu".to_string() libelle="Lieu".to_string() valeur=lieu requis=true/>
        <ZoneTexte id="cd-deloc".to_string() libelle="Si la séance se tient hors de l'établissement : motif".to_string()
            valeur=delocalisation/>
        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(planifier)>"Planifier la séance"</Bouton>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instant_de_paris_et_codes_inconnus() {
        let i = instant("2027-01-15T18:00").expect("date lisible");
        assert_eq!(i.to_rfc3339(), "2027-01-15T17:00:00+00:00");
        assert!(instant("").is_err());
        assert_eq!(libelle(FORMATIONS, "lycee"), "Lycée");
        assert_eq!(libelle(FORMATIONS, "autre"), "autre");
    }
}
