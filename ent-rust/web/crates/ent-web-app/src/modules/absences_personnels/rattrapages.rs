//! Rattrapages dus (socle 15, A8, ABP-190 à 199) : les heures qu'un agent absent doit rendre, **en cours, en retard,
//! soldées**. L'agent propose des créneaux ; la direction confirme, prolonge l'échéance, requalifie en retenue ou
//! abandonne ; direction et CPE attestent qu'un créneau a été assuré quand aucun appel ne le prouve.
//!
//! Le serveur juge : un agent ne voit et ne propose que **ses** rattrapages ; la liste de l'établissement est réservée
//! à qui valide ou lit la nature ; l'abandon est à la direction ; « personne ne décide de son propre rattrapage ».
//! Aucune nature d'absence ni texte libre n'est lu : les DTO n'en portent pas. Les motifs sont des codes.
//!
//! La requalification en retenue **ne retient rien** : elle change le traitement de l'absence, la décision de retenue
//! reste humaine (paie). L'écran le dit avant de la proposer.

use ent_types::absences_personnels::{CreneauRattrapageDto, RattrapageDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::{charger_noms, GardePersonnel};
use super::modele_heures::Noms;
use super::modele_rattrapages::{
    compter, controle_abandon, controle_prolongation, creneaux_a_attester, creneaux_a_confirmer,
    creneaux_tries, est_clos, heures_texte, libelle_etat_creneau, libelle_etat_rattrapage,
    libelle_forme, libelle_preuve, motif_facultatif, motif_libelle, peut_proposer,
    plages_depuis_saisies, progression, synthese, ton_etat_creneau, ton_etat_rattrapage, trier,
    SaisiePlage, MOTIFS_RATTRAPAGE, PROPOSITIONS_MAX,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, date_complete, date_heure_paris};

#[component]
pub fn PageRattrapages() -> impl IntoView {
    view! {
        <Title text="Rattrapages"/>
        <GardePersonnel
            titre="Rattrapages"
            sous_titre="Les heures à rendre après une absence : créneaux proposés, confirmés, assurés."
        >
            <Contenu/>
        </GardePersonnel>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Vue {
    /// Mes rattrapages : je propose des créneaux.
    Agent,
    /// Ceux de l'établissement : je confirme, prolonge, requalifie, abandonne.
    Gestion,
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("mes".to_string());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noms = charger_noms();
    let options = move || {
        let m = moteur.get();
        let mut o = vec![OptionSegment::new("mes", "Mes rattrapages")];
        if m.a("personnels.absences.valider") || m.a("personnels.absences.lire_nature") {
            o.push(OptionSegment::new("suivi", "Suivi de l'établissement"));
        }
        if m.a("personnels.rcd.gerer") {
            o.push(OptionSegment::new("perdues", "Cours perdus par les élèves"));
        }
        o
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="absp-onglets">
            {move || view! {
                <Segmente nom="absp-section-rattrapages" legende="Section" options=options() valeur=section/>
            }}
        </div>
        {move || {
            let m = moteur.get();
            let suivi = m.a("personnels.absences.valider") || m.a("personnels.absences.lire_nature");
            match section.get().as_str() {
                "perdues" if m.a("personnels.rcd.gerer") => view! { <SectionCoursPerdus/> }.into_any(),
                "suivi" if suivi => view! { <SectionSuivi version=version noms=noms ecriture=ecriture/> }.into_any(),
                _ => view! { <SectionMes version=version noms=noms ecriture=ecriture/> }.into_any(),
            }
        }}
    }
}

// ───────────────────────────── Cours perdus (ABP-198) ─────────────────────────────

/// Les heures de cours que les élèves n'ont pas eues, à rattraper sans dette d'un agent.
#[component]
fn SectionCoursPerdus() -> impl IntoView {
    let aujourd = crate::noyau::temps::aujourdhui();
    let du = RwSignal::new(
        (aujourd - chrono::Duration::days(60))
            .format("%Y-%m-%d")
            .to_string(),
    );
    let au = RwSignal::new(aujourd.format("%Y-%m-%d").to_string());
    let liste = LocalResource::new(move || {
        let bornes = (
            du.get().parse::<chrono::NaiveDate>(),
            au.get().parse::<chrono::NaiveDate>(),
        );
        async move {
            match bornes {
                (Ok(du), Ok(au)) => {
                    Some(session::client().absp_heures_eleves_perdues(du, au).await)
                }
                _ => None,
            }
        }
    });
    view! {
        <ChampTexte id="absp-perdus-du" libelle="Du" valeur=du genre="date"/>
        <ChampTexte id="absp-perdus-au" libelle="Au" valeur=au genre="date"/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des cours perdus…"/> }.into_any(),
            Some(None) => view! { <p>"Indiquez les deux dates."</p> }.into_any(),
            Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Some(Ok(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucun cours perdu" message="Aucun cours non assuré sur cette période."/>
            }.into_any(),
            Some(Some(Ok(l))) => {
                let total: i32 = l.iter().map(|s| s.minutes).sum();
                view! {
                    <p role="status">{format!("{} cours non assurés, soit {}.", l.len(), heures_texte(f64::from(total) / 60.0))}</p>
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__principal">{format!("{} · {}", s.classe, s.matiere)}</span>
                                <span class="ui-liste__detail">{format!("{} de {} à {}", date_complete(s.jour), s.heure_debut.format("%H:%M"), s.heure_fin.format("%H:%M"))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

// ───────────────────────────── Mes rattrapages ─────────────────────────────

#[component]
fn SectionMes(
    version: RwSignal<u32>,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().absp_mes_rattrapages().await }
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos rattrapages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! {
                <EtatVide
                    titre="Aucun rattrapage à rendre"
                    message="Quand une absence de cours doit être rattrapée, les heures dues apparaissent ici et vous proposez vos créneaux."
                />
            }
            .into_any(),
            Some(Ok(v)) => view! { <ListeRattrapages v=v vue=Vue::Agent gere=false noms=noms ecriture=ecriture/> }.into_any(),
        }}
    }
}

// ───────────────────────────── Suivi de l'établissement ─────────────────────────────

#[component]
fn SectionSuivi(
    version: RwSignal<u32>,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let avec_clos = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let ouverts = !avec_clos.get();
        async move { session::client().absp_rattrapages(ouverts).await }
    });
    view! {
        <div class="absp-barre">
            <Case id="absp-rattrapages-clos" libelle="Afficher aussi les rattrapages clos" coche=avec_clos/>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des rattrapages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! {
                <EtatVide titre="Aucun rattrapage" message="Aucun agent n'a d'heures à rattraper pour le moment."/>
            }
            .into_any(),
            Some(Ok(v)) => {
                let gere = moteur.get().a("personnels.absences.valider");
                view! { <ListeRattrapages v=v vue=Vue::Gestion gere=gere noms=noms ecriture=ecriture/> }.into_any()
            }
        }}
    }
}

#[component]
fn ListeRattrapages(
    v: Vec<RattrapageDto>,
    vue: Vue,
    gere: bool,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
) -> impl IntoView {
    let phrase = synthese(compter(&v));
    let v = trier(v);
    view! {
        <p class="absp-synthese" role="status">{phrase}</p>
        <ul class="absp-liste">
            {v.into_iter().map(|r| view! { <CarteRattrapage r=r vue=vue gere=gere noms=noms ecriture=ecriture/> }).collect_view()}
        </ul>
    }
}

#[component]
fn CarteRattrapage(
    r: RattrapageDto,
    vue: Vue,
    gere: bool,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = r.id;
    let agent = r.agent_id;
    let clos = est_clos(&r.etat);
    let echeance = format!(
        "{}{}",
        date_complete(r.echeance),
        if r.en_retard { " (dépassée)" } else { "" }
    );
    let titre = match vue {
        Vue::Agent => format!(
            "À rendre avant le {}",
            date_complete(r.echeance).to_lowercase()
        ),
        Vue::Gestion => String::new(),
    };
    let proposable = vue == Vue::Agent && peut_proposer(&r);
    let decidable = vue == Vue::Gestion && gere && !clos;
    let motif = r.motif_code.as_deref().map(motif_libelle);
    let a_confirmer: Vec<Uuid> = creneaux_a_confirmer(&r).iter().map(|c| c.id).collect();
    let a_attester: Vec<Uuid> = creneaux_a_attester(&r).iter().map(|c| c.id).collect();
    let creneaux: Vec<CreneauRattrapageDto> = creneaux_tries(&r).into_iter().cloned().collect();
    let ouvrir_prolonger = RwSignal::new(false);
    let ouvrir_retenue = RwSignal::new(false);
    let ouvrir_abandon = RwSignal::new(false);
    let ouvrir_proposer = RwSignal::new(false);
    let echeance_actuelle = r.echeance;
    view! {
        <li class="absp-carte" class:absp-carte--retard=r.en_retard>
            <div class="absp-carte__tete">
                {match vue {
                    Vue::Gestion => view! {
                        <strong class="absp-carte__titre">{move || noms.get().unwrap_or_default().nom(agent)}</strong>
                    }.into_any(),
                    Vue::Agent => view! { <strong class="absp-carte__titre">{titre.clone()}</strong> }.into_any(),
                }}
                <Badge libelle=libelle_etat_rattrapage(&r.etat) ton=ton_etat_rattrapage(&r.etat, r.en_retard)/>
                {r.en_retard.then(|| view! { <Badge libelle="En retard" ton=ent_web_ui::TonEtat::Mal/> })}
            </div>
            <p class="absp-carte__detail">{libelle_forme(&r.forme)}</p>
            <p class="absp-carte__detail">{progression(&r)}</p>
            <p class="absp-carte__detail">{format!("Échéance : {echeance}.")}</p>
            {motif.map(|m| view! { <p class="absp-carte__detail">{format!("Motif de la décision : {m}.")}</p> })}
            {(!creneaux.is_empty()).then(|| view! {
                <ul class="absp-sous-liste" aria-label="Créneaux">
                    {creneaux.into_iter().map(|c| {
                        let confirmer = decidable && a_confirmer.contains(&c.id);
                        let attester = gere && vue == Vue::Gestion && a_attester.contains(&c.id);
                        view! { <LigneCreneau rid=id c=c confirmer=confirmer attester=attester ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            })}
            <p class="absp-carte__actions">
                {proposable.then(|| view! {
                    <Bouton
                        taille=Taille::Compacte
                        libelle_accessible="Proposer des créneaux de rattrapage"
                        on_click=Callback::new(move |_| ouvrir_proposer.set(true))
                    >
                        "Proposer des créneaux"
                    </Bouton>
                })}
                {decidable.then(|| view! {
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        libelle_accessible="Prolonger l'échéance de ce rattrapage"
                        on_click=Callback::new(move |_| ouvrir_prolonger.set(true))
                    >
                        "Prolonger l'échéance"
                    </Bouton>
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        libelle_accessible="Requalifier ce rattrapage en retenue"
                        on_click=Callback::new(move |_| ouvrir_retenue.set(true))
                    >
                        "Requalifier en retenue"
                    </Bouton>
                    <Bouton
                        variante=Variante::Danger
                        taille=Taille::Compacte
                        libelle_accessible="Abandonner ce rattrapage"
                        on_click=Callback::new(move |_| ouvrir_abandon.set(true))
                    >
                        "Abandonner"
                    </Bouton>
                })}
            </p>
            {proposable.then(|| view! { <DialogueProposer id=id ouvert=ouvrir_proposer ecriture=ecriture/> })}
            {decidable.then(|| view! {
                <DialogueProlonger id=id actuelle=echeance_actuelle ouvert=ouvrir_prolonger ecriture=ecriture/>
                <DialogueRetenue id=id ouvert=ouvrir_retenue ecriture=ecriture/>
                <DialogueAbandon id=id ouvert=ouvrir_abandon ecriture=ecriture/>
            })}
        </li>
    }
}

/// Un créneau : quand, état, preuve ; confirmer (direction) ou attester (direction, CPE).
#[component]
fn LigneCreneau(
    rid: Uuid,
    c: CreneauRattrapageDto,
    confirmer: bool,
    attester: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let cid = c.id;
    let debut = a_paris(c.debut);
    let fin = a_paris(c.fin);
    let quand = if debut.date() == fin.date() {
        format!(
            "{}, de {} à {}",
            date_heure_paris(c.debut)
                .split(", ")
                .next()
                .unwrap_or_default(),
            debut.format("%H:%M"),
            fin.format("%H:%M")
        )
    } else {
        format!(
            "{} → {}",
            date_heure_paris(c.debut),
            date_heure_paris(c.fin)
        )
    };
    let duree = heures_texte(f64::from(c.minutes) / 60.0);
    let preuve = c.preuve.as_deref().map(libelle_preuve);
    let resume = format!("{quand} ({duree})");
    let resume_c = resume.clone();
    let resume_a = resume.clone();
    view! {
        <li class="absp-creneau">
            <span>{resume}</span>
            <Badge libelle=libelle_etat_creneau(&c.etat) ton=ton_etat_creneau(&c.etat)/>
            {preuve.map(|p| view! { <span class="texte-attenue">{format!("({p})")}</span> })}
            {confirmer.then(|| view! {
                <Bouton
                    taille=Taille::Compacte
                    libelle_accessible=format!("Confirmer le créneau : {resume_c}")
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().absp_confirmer_creneau(rid, cid).await?;
                            Ok("Créneau confirmé : l'agent est prévenu.".to_string())
                        });
                    })
                >
                    "Confirmer"
                </Bouton>
            })}
            {attester.then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    taille=Taille::Compacte
                    libelle_accessible=format!("Attester que le créneau a été assuré : {resume_a}")
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().absp_attester_creneau(rid, cid).await?;
                            Ok("Créneau attesté comme assuré.".to_string())
                        });
                    })
                >
                    "Attester qu'il a eu lieu"
                </Bouton>
            })}
        </li>
    }
}

// ───────────────────────────── Dialogues ─────────────────────────────

#[derive(Clone, Copy)]
struct LigneSaisie {
    cle: u32,
    jour: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
}

impl LigneSaisie {
    fn nouvelle(cle: u32) -> Self {
        Self {
            cle,
            jour: RwSignal::new(String::new()),
            debut: RwSignal::new(String::new()),
            fin: RwSignal::new(String::new()),
        }
    }

    fn saisie(&self) -> SaisiePlage {
        SaisiePlage {
            jour: self.jour.get_untracked(),
            debut: self.debut.get_untracked(),
            fin: self.fin.get_untracked(),
        }
    }
}

/// L'agent propose un ou plusieurs créneaux (ABP-192). Le serveur refuse un créneau qui chevauche un de ses cours.
#[component]
fn DialogueProposer(id: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let prochaine_cle = RwSignal::new(1u32);
    let lignes = RwSignal::new(vec![LigneSaisie::nouvelle(0)]);
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |_| {
        if lignes.with(Vec::len) >= PROPOSITIONS_MAX {
            return;
        }
        let cle = prochaine_cle.get_untracked();
        prochaine_cle.set(cle + 1);
        lignes.update(|l| l.push(LigneSaisie::nouvelle(cle)));
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisies: Vec<SaisiePlage> =
            lignes.with_untracked(|l| l.iter().map(LigneSaisie::saisie).collect());
        let plages = match plages_depuis_saisies(&saisies) {
            Ok(p) => p,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        ouvert.set(false);
        let n = plages.len();
        ecriture.lancer(async move {
            session::client().absp_proposer_creneaux(id, plages).await?;
            Ok(if n > 1 {
                format!("{n} créneaux proposés : la direction doit les confirmer.")
            } else {
                "Créneau proposé : la direction doit le confirmer.".to_string()
            })
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Proposer des créneaux de rattrapage" id=format!("absp-rattr-prop-{id}")>
            <form class="absp-formulaire" on:submit=envoyer>
                <p class="texte-attenue">
                    "Heure de Paris. Un créneau dure de 1 minute à 12 heures et ne peut pas chevaucher un de vos cours. La direction confirme ensuite."
                </p>
                <For
                    each=move || lignes.get()
                    key=|l| l.cle
                    children=move |l| {
                        let rang = l.cle + 1;
                        view! {
                            <fieldset class="absp-plage">
                                <legend>{format!("Créneau {rang}")}</legend>
                                <ChampTexte id=format!("absp-rattr-{id}-{}-jour", l.cle) libelle="Jour" valeur=l.jour genre="date"/>
                                <ChampTexte id=format!("absp-rattr-{id}-{}-debut", l.cle) libelle="Début" valeur=l.debut genre="time"/>
                                <ChampTexte id=format!("absp-rattr-{id}-{}-fin", l.cle) libelle="Fin" valeur=l.fin genre="time"/>
                            </fieldset>
                        }
                    }
                />
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <p class="absp-carte__actions">
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        desactive=Signal::derive(move || lignes.with(Vec::len) >= PROPOSITIONS_MAX)
                        on_click=Callback::new(move |_| ajouter(()))
                    >
                        "Ajouter un créneau"
                    </Bouton>
                </p>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton soumettre=true>"Proposer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

fn options_motifs(avec_vide: &str) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), avec_vide.to_string())];
    o.extend(
        MOTIFS_RATTRAPAGE
            .iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
    );
    o
}

/// ABP-195 : prolonger l'échéance, motif codé.
#[component]
fn DialogueProlonger(
    id: Uuid,
    actuelle: chrono::NaiveDate,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let echeance = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (nouvelle, code) = match controle_prolongation(
            &echeance.get_untracked(),
            actuelle,
            &motif.get_untracked(),
        ) {
            Ok(v) => v,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .absp_prolonger_rattrapage(id, nouvelle, &code)
                .await?;
            Ok("Échéance prolongée : l'agent est prévenu.".to_string())
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Prolonger l'échéance" id=format!("absp-rattr-prol-{id}")>
            <form class="absp-formulaire" on:submit=envoyer>
                <p>{format!("Échéance actuelle : {}.", date_complete(actuelle))}</p>
                <ChampTexte id=format!("absp-rattr-prol-{id}-date") libelle="Nouvelle échéance" valeur=echeance genre="date" requis=true/>
                <Selection id=format!("absp-rattr-prol-{id}-motif") libelle="Motif" valeur=motif options=options_motifs("Choisir le motif") requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton soumettre=true>"Prolonger"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// ABP-196 : requalifier en retenue. Ne retient rien : la décision de retenue reste humaine.
#[component]
fn DialogueRetenue(id: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code = motif_facultatif(&motif.get_untracked());
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client().absp_retenue_rattrapage(id, code).await?;
            Ok("Rattrapage requalifié en retenue : l'agent est prévenu.".to_string())
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Requalifier en retenue" id=format!("absp-rattr-ret-{id}")>
            <form class="absp-formulaire" on:submit=envoyer>
                <p>
                    "Les heures non rattrapées deviennent une retenue : le traitement de l'absence change et l'agent en est prévenu. "
                    "Rien n'est retenu sur la paie à cet instant, la décision de retenue reste humaine."
                </p>
                <Selection id=format!("absp-rattr-ret-{id}-motif") libelle="Motif (facultatif)" valeur=motif options=options_motifs("Sans motif")/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true>"Requalifier en retenue"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// ABP-197 : abandonner (direction), motif codé obligatoire.
#[component]
fn DialogueAbandon(id: Uuid, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let confirme = RwSignal::new(false);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code = match controle_abandon(&motif.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        if !confirme.get_untracked() {
            erreur.set(Some("Cochez la case pour confirmer l'abandon.".into()));
            return;
        }
        erreur.set(None);
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .absp_abandonner_rattrapage(id, Some(code))
                .await?;
            Ok("Rattrapage abandonné.".to_string())
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Abandonner le rattrapage" id=format!("absp-rattr-aban-{id}")>
            <form class="absp-formulaire" on:submit=envoyer>
                <p>"Le rattrapage est clos sans que les heures soient rendues. Cette décision est réservée à la direction et tracée."</p>
                <Selection id=format!("absp-rattr-aban-{id}-motif") libelle="Motif" valeur=motif options=options_motifs("Choisir le motif") requis=true/>
                <Case id=format!("absp-rattr-aban-{id}-ok") libelle="Je confirme l'abandon de ce rattrapage" coche=confirme/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true>"Abandonner"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
